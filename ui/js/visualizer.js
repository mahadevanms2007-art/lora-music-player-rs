(() => {
'use strict';

// Radial mini-visualizer around the spinning disc perimeter.

class DiscVisualizer {
  constructor(canvas, discElement) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.discElement = discElement;
    this.barCount = 72;
    this.smoothed = new Float32Array(this.barCount);
    this.accentRgb = [92, 184, 255];
    this.gain = 1.1;
    this.phase = 0;

    this.discRadius = 0;
    this.silentPlayingFrames = 0;
    this.resize();
    window.addEventListener('resize', () => this.resize());
    if (typeof ResizeObserver !== 'undefined') {
      this._ro = new ResizeObserver(() => this.resize());
      this._ro.observe(this.canvas);
    }
  }

  setAccent(rgb) {
    if (Array.isArray(rgb) && rgb.length === 3) {
      this.accentRgb = rgb;
    }
  }

  setGain(gain) {
    this.gain = gain;
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.width = rect.width;
    this.height = rect.height;
    this.discRadius = this.discElement.offsetWidth ? this.discElement.offsetWidth / 2 : this.width * 0.28;
    if (rect.width > 0 && rect.height > 0) {
      this.canvas.width = Math.max(1, Math.round(rect.width * dpr));
      this.canvas.height = Math.max(1, Math.round(rect.height * dpr));
      this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
  }

  draw(freqData, isPlaying) {
    if (!this.width || !this.height || !this.discRadius) {
      this.resize();
    }
    const { ctx, width, height, barCount, smoothed, accentRgb, gain } = this;
    if (!width || !height) return;

    ctx.clearRect(0, 0, width, height);

    const cx = width / 2;
    const cy = height / 2;
    const discRadius = this.discRadius || (this.discElement.offsetWidth ? this.discElement.offsetWidth / 2 : width * 0.28);
    const baseRadius = discRadius + 4;
    const maxSafeBar = Math.min(46, Math.max(18, Math.min(cx, cy) - baseRadius - 12));
    const [r, g, b] = accentRgb;

    this.phase += isPlaying ? 0.006 : 0.0012;

    let energySum = 0;
    const halfBars = barCount / 2;
    const totalBins = freqData ? freqData.length : 0;

    // Compute per-band dynamic baseline so loud mastered tracks still show crisp peaks/valleys
    let frameMean = 0;
    if (freqData && isPlaying && totalBins > 0) {
      for (let k = 1; k < Math.min(totalBins, 160); k++) {
        frameMean += freqData[k];
      }
      frameMean /= Math.min(totalBins, 160) - 1;
    }

    if (isPlaying) {
      this.silentPlayingFrames = frameMean > 0.2 ? 0 : this.silentPlayingFrames + 1;
    } else {
      this.silentPlayingFrames = 0;
    }
    const useLiveFft = freqData && isPlaying && totalBins > 0 && this.silentPlayingFrames <= 18;

    for (let i = 0; i < barCount; i++) {
      let target = 0.03;
      if (useLiveFft) {
        const folded = i < halfBars ? i : barCount - 1 - i;
        const frac = folded / (halfBars - 1);
        // Log-scaled bin mapping from sub-bass (bin 1) up to treble (~bin 165)
        const binFloat = 1 + Math.pow(frac, 1.85) * Math.min(totalBins - 2, 165);
        const b0 = Math.floor(binFloat);
        const b1 = Math.min(totalBins - 1, b0 + 1);
        const mix = binFloat - b0;
        const rawByte = freqData[b0] * (1 - mix) + freqData[b1] * mix;

        // Emphasize contrast above local floor + slight high-frequency lift so treble dances clearly
        const norm = rawByte / 255;
        const trebbleLift = 1 + frac * 0.32;
        const dynamic = Math.max(0, (rawByte - frameMean * 0.28) / 200);
        target = Math.pow(norm, 1.8) * 0.72 * trebbleLift + Math.pow(dynamic, 1.4) * 0.45;
        target *= gain;
      } else if (isPlaying) {
        const folded = i < halfBars ? i : barCount - 1 - i;
        const frac = folded / (halfBars - 1);
        const bass = Math.pow(Math.max(0, Math.sin(this.phase * 14)), 2) * (1 - frac) * 0.72;
        const mid = (0.28 + 0.25 * Math.sin(this.phase * 9 + folded * 0.55)) * Math.sin(frac * Math.PI);
        const high = (0.18 + 0.24 * Math.abs(Math.cos(this.phase * 19 + folded * 1.1))) * frac;
        target = Math.min(1, (0.08 + bass + mid + high) * gain);
      }

      // Fast attack, responsive decay
      if (target > smoothed[i]) {
        smoothed[i] += (target - smoothed[i]) * 0.48;
      } else {
        smoothed[i] += (target - smoothed[i]) * 0.18;
      }

      const val = Math.min(1.0, Math.max(0, smoothed[i]));
      energySum += val;

      const angle = (i / barCount) * Math.PI * 2 - Math.PI / 2;
      const barLen = 3 + val * (maxSafeBar - 3);
      const x1 = cx + Math.cos(angle) * baseRadius;
      const y1 = cy + Math.sin(angle) * baseRadius;
      const x2 = cx + Math.cos(angle) * (baseRadius + barLen);
      const y2 = cy + Math.sin(angle) * (baseRadius + barLen);

      const alpha = Math.min(0.95, 0.24 + val * 0.72);
      ctx.strokeStyle = `rgba(${r}, ${g}, ${b}, ${alpha.toFixed(3)})`;
      ctx.lineWidth = 2.6;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();

      // Subtle outer micro-particle on genuine frequency peaks
      if (val > 0.36) {
        const dotDist = Math.min(Math.min(cx, cy) - 3, baseRadius + barLen + 5 + val * 4);
        const dx = cx + Math.cos(angle) * dotDist;
        const dy = cy + Math.sin(angle) * dotDist;
        ctx.fillStyle = `rgba(255, 255, 255, ${(alpha * 0.7).toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(dx, dy, 1.4, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // Subtle inner reactive ring hugging the vinyl rim
    const avgEnergy = energySum / barCount;
    ctx.strokeStyle = `rgba(${r}, ${g}, ${b}, ${(0.14 + avgEnergy * 0.35).toFixed(3)})`;
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.arc(cx, cy, baseRadius - 2, 0, Math.PI * 2);
    ctx.stroke();

    return avgEnergy;
  }
}

window.Aura = window.Aura || {};
window.Aura.DiscVisualizer = DiscVisualizer;
})();
