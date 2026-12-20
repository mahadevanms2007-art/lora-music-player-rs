(() => {
'use strict';

// Radial mini-visualizer around the spinning disc perimeter (batched canvas strokes for low CPU).

const ALPHA_BUCKETS = 6;

class DiscVisualizer {
  constructor(canvas, discElement) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.discElement = discElement;
    this.barCount = 72;
    this.smoothed = new Float32Array(this.barCount);
    this.anglesCos = new Float32Array(this.barCount);
    this.anglesSin = new Float32Array(this.barCount);
    for (let i = 0; i < this.barCount; i++) {
      const angle = (i / this.barCount) * Math.PI * 2 - Math.PI / 2;
      this.anglesCos[i] = Math.cos(angle);
      this.anglesSin[i] = Math.sin(angle);
    }

    this.accentRgb = [92, 184, 255];
    this.bucketColors = new Array(ALPHA_BUCKETS);
    this.ringBaseAlpha = 0.14;
    this._rebuildColors();

    this.gain = 1.1;
    this.phase = 0;
    this.lastEnergy = 0;
    this.discRadius = 0;
    this.silentPlayingFrames = 0;
    this.onResizeCallback = null;

    this.resize();
    window.addEventListener('resize', () => {
      this.resize();
      if (this.onResizeCallback) this.onResizeCallback();
    });
    if (typeof ResizeObserver !== 'undefined') {
      this._ro = new ResizeObserver(() => {
        this.resize();
        if (this.onResizeCallback) this.onResizeCallback();
      });
      this._ro.observe(this.canvas);
    }
  }

  _rebuildColors() {
    const [r, g, b] = this.accentRgb;
    for (let k = 0; k < ALPHA_BUCKETS; k++) {
      const t = (k + 0.5) / ALPHA_BUCKETS;
      const alpha = Math.min(0.95, 0.24 + t * 0.72);
      this.bucketColors[k] = `rgba(${r}, ${g}, ${b}, ${alpha.toFixed(3)})`;
    }
  }

  setAccent(rgb) {
    if (Array.isArray(rgb) && rgb.length === 3) {
      this.accentRgb = rgb;
      this._rebuildColors();
    }
  }

  setGain(gain) {
    this.gain = gain;
  }

  setOnResize(cb) {
    this.onResizeCallback = typeof cb === 'function' ? cb : null;
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 1.25);
    this.width = rect.width;
    this.height = rect.height;
    this.discRadius = this.discElement.offsetWidth ? this.discElement.offsetWidth / 2 : this.width * 0.28;
    if (rect.width > 0 && rect.height > 0) {
      const nextW = Math.max(1, Math.round(rect.width * dpr));
      const nextH = Math.max(1, Math.round(rect.height * dpr));
      if (this.canvas.width !== nextW || this.canvas.height !== nextH) {
        this.canvas.width = nextW;
        this.canvas.height = nextH;
      }
      this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
  }

  draw(freqData, isPlaying) {
    if (!this.width || !this.height || !this.discRadius) {
      this.resize();
    }
    const { ctx, width, height, barCount, smoothed, accentRgb, gain, anglesCos, anglesSin } = this;
    if (!width || !height) return { energy: 0, settled: true };

    ctx.clearRect(0, 0, width, height);

    const cx = width / 2;
    const cy = height / 2;
    const discRadius = this.discRadius || (this.discElement.offsetWidth ? this.discElement.offsetWidth / 2 : width * 0.28);
    const baseRadius = discRadius + 4;
    const maxSafeBar = Math.min(46, Math.max(18, Math.min(cx, cy) - baseRadius - 12));
    const maxBarGrow = maxSafeBar - 3;
    const maxDotDist = Math.min(cx, cy) - 3;
    const [r, g, b] = accentRgb;

    this.phase += isPlaying ? 0.012 : 0.0012;

    let energySum = 0;
    let maxDelta = 0;
    const halfBars = barCount / 2;
    const totalBins = freqData ? freqData.length : 0;

    let frameMean = 0;
    if (freqData && isPlaying && totalBins > 0) {
      const limit = Math.min(totalBins, 160);
      for (let k = 1; k < limit; k++) {
        frameMean += freqData[k];
      }
      frameMean /= limit - 1;
    }

    if (isPlaying) {
      this.silentPlayingFrames = frameMean > 0.2 ? 0 : this.silentPlayingFrames + 1;
    } else {
      this.silentPlayingFrames = 0;
    }
    const useLiveFft = freqData && isPlaying && totalBins > 0 && this.silentPlayingFrames <= 18;

    const buckets = new Array(ALPHA_BUCKETS);
    for (let k = 0; k < ALPHA_BUCKETS; k++) buckets[k] = [];
    const peakDots = [];

    for (let i = 0; i < barCount; i++) {
      let target = 0.03;
      if (useLiveFft) {
        const folded = i < halfBars ? i : barCount - 1 - i;
        const frac = folded / (halfBars - 1);
        const binFloat = 1 + Math.pow(frac, 1.85) * Math.min(totalBins - 2, 165);
        const b0 = Math.floor(binFloat);
        const b1 = Math.min(totalBins - 1, b0 + 1);
        const mix = binFloat - b0;
        const rawByte = freqData[b0] * (1 - mix) + freqData[b1] * mix;

        const norm = rawByte / 255;
        const trebleLift = 1 + frac * 0.32;
        const dynamic = Math.max(0, (rawByte - frameMean * 0.28) / 200);
        target = Math.pow(norm, 1.8) * 0.72 * trebleLift + Math.pow(dynamic, 1.4) * 0.45;
        target *= gain;
      } else if (isPlaying) {
        const folded = i < halfBars ? i : barCount - 1 - i;
        const frac = folded / (halfBars - 1);
        const bass = Math.pow(Math.max(0, Math.sin(this.phase * 14)), 2) * (1 - frac) * 0.72;
        const mid = (0.28 + 0.25 * Math.sin(this.phase * 9 + folded * 0.55)) * Math.sin(frac * Math.PI);
        const high = (0.18 + 0.24 * Math.abs(Math.cos(this.phase * 19 + folded * 1.1))) * frac;
        target = Math.min(1, (0.08 + bass + mid + high) * gain);
      }

      const prev = smoothed[i];
      const rate = target > prev ? 0.54 : 0.24;
      const next = prev + (target - prev) * rate;
      const delta = Math.abs(next - target);
      if (delta > maxDelta) maxDelta = delta;
      smoothed[i] = delta < 0.002 ? target : next;

      const val = Math.min(1.0, Math.max(0, smoothed[i]));
      energySum += val;

      const cos = anglesCos[i];
      const sin = anglesSin[i];
      const barLen = 3 + val * maxBarGrow;
      const x1 = cx + cos * baseRadius;
      const y1 = cy + sin * baseRadius;
      const x2 = cx + cos * (baseRadius + barLen);
      const y2 = cy + sin * (baseRadius + barLen);

      const bucketIdx = Math.min(ALPHA_BUCKETS - 1, Math.floor(val * ALPHA_BUCKETS));
      buckets[bucketIdx].push(x1, y1, x2, y2);

      if (val > 0.36) {
        const dotDist = Math.min(maxDotDist, baseRadius + barLen + 5 + val * 4);
        peakDots.push(cx + cos * dotDist, cy + sin * dotDist);
      }
    }

    // Batch all 72 bars into at most 6 stroke() calls instead of 72
    ctx.lineWidth = 2.6;
    ctx.lineCap = 'round';
    for (let k = 0; k < ALPHA_BUCKETS; k++) {
      const segs = buckets[k];
      if (segs.length === 0) continue;
      ctx.strokeStyle = this.bucketColors[k];
      ctx.beginPath();
      for (let j = 0; j < segs.length; j += 4) {
        ctx.moveTo(segs[j], segs[j + 1]);
        ctx.lineTo(segs[j + 2], segs[j + 3]);
      }
      ctx.stroke();
    }

    if (peakDots.length > 0) {
      ctx.fillStyle = 'rgba(255, 255, 255, 0.56)';
      ctx.beginPath();
      for (let j = 0; j < peakDots.length; j += 2) {
        const dx = peakDots[j];
        const dy = peakDots[j + 1];
        ctx.moveTo(dx + 1.4, dy);
        ctx.arc(dx, dy, 1.4, 0, Math.PI * 2);
      }
      ctx.fill();
    }

    const avgEnergy = energySum / barCount;
    this.lastEnergy = avgEnergy;
    ctx.strokeStyle = `rgba(${r}, ${g}, ${b}, ${(this.ringBaseAlpha + avgEnergy * 0.35).toFixed(3)})`;
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.arc(cx, cy, baseRadius - 2, 0, Math.PI * 2);
    ctx.stroke();

    return { energy: avgEnergy, settled: !isPlaying && maxDelta < 0.002 };
  }
}

window.Aura = window.Aura || {};
window.Aura.DiscVisualizer = DiscVisualizer;
})();
