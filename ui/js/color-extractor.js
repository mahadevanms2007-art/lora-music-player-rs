(() => {
'use strict';

// Extracts a cohesive dark-atmospheric palette and glowing accent from an album cover image.

function rgbToHsl(r, g, b) {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  let h = 0;
  let s = 0;
  const l = (max + min) / 2;

  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case r:
        h = (g - b) / d + (g < b ? 6 : 0);
        break;
      case g:
        h = (b - r) / d + 2;
        break;
      case b:
        h = (r - g) / d + 4;
        break;
    }
    h /= 6;
  }
  return [h * 360, s, l];
}

function hslToRgb(h, s, l) {
  h = ((h % 360) + 360) % 360 / 360;
  if (s === 0) {
    const v = Math.round(l * 255);
    return [v, v, v];
  }
  const hue2rgb = (p, q, t) => {
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [
    Math.round(hue2rgb(p, q, h + 1 / 3) * 255),
    Math.round(hue2rgb(p, q, h) * 255),
    Math.round(hue2rgb(p, q, h - 1 / 3) * 255),
  ];
}

function clamp(v, min, max) {
  return Math.min(max, Math.max(min, v));
}

function toHex([r, g, b]) {
  return (
    '#' +
    [r, g, b]
      .map((x) => clamp(Math.round(x), 0, 255).toString(16).padStart(2, '0'))
      .join('')
  );
}

function loadCorsImage(src) {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  return new Promise((resolve, reject) => {
    img.onload = () => resolve(img);
    img.onerror = reject;
    img.src = src;
  });
}

function readImageData(img) {
  const size = 64;
  const canvas = document.createElement('canvas');
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(img, 0, 0, size, size);
  return ctx.getImageData(0, 0, size, size).data;
}

async function loadImagePixels(imageUrl) {
  try {
    const img = await loadCorsImage(imageUrl);
    return readImageData(img);
  } catch (err) {
    // WebKitGTK / WebView2 CORS fallback via Rust backend cover proxy
    if (/^https:\/\//i.test(String(imageUrl || '')) && window.LoraDesktop?.apiUrl) {
      const proxyUrl = await window.LoraDesktop.apiUrl(
        `/api/cover?url=${encodeURIComponent(imageUrl)}`
      );
      const proxiedImg = await loadCorsImage(proxyUrl);
      return readImageData(proxiedImg);
    }
    throw err;
  }
}

async function extractPaletteFromUrl(imageUrl) {
  const data = await loadImagePixels(imageUrl);
  const chromaticBuckets = new Map();
  const fallbackBuckets = new Map();

  const addSample = (map, h, s, l, r, g, b, weight) => {
    const qH = (Math.round(h / 24) * 24) % 360;
    const key = String(qH);
    let entry = map.get(key);
    if (!entry) {
      entry = { rSum: 0, gSum: 0, bSum: 0, wSum: 0, count: 0 };
      map.set(key, entry);
    }
    entry.rSum += r * weight;
    entry.gSum += g * weight;
    entry.bSum += b * weight;
    entry.wSum += weight;
    entry.count += 1;
  };

  for (let i = 0; i < data.length; i += 4) {
    const a = data[i + 3];
    if (a < 128) continue;
    const r = data[i];
    const g = data[i + 1];
    const b = data[i + 2];
    const [h, s, l] = rgbToHsl(r, g, b);

    addSample(fallbackBuckets, h, s, l, r, g, b, 1);

    // Ignore near-white backgrounds, near-black shadows, and desaturated grays
    if (s < 0.16 || l < 0.07 || l > 0.92) continue;

    const midLightness = 1 - Math.abs(l - 0.5) * 0.85;
    const weight = (0.5 + s * 1.15) * midLightness;
    addSample(chromaticBuckets, h, s, l, r, g, b, weight);
  }

  const sourceMap = chromaticBuckets.size > 0 ? chromaticBuckets : fallbackBuckets;
  const ranked = [...sourceMap.values()]
    .map((e) => {
      const r = e.rSum / e.wSum;
      const g = e.gSum / e.wSum;
      const b = e.bSum / e.wSum;
      const [h, s, l] = rgbToHsl(r, g, b);
      // Favor colors with real visual area on the cover, not tiny accent specks
      return { r, g, b, h, s, l, count: e.count, score: e.wSum * (0.65 + s * 0.7) };
    })
    .sort((a, b) => b.score - a.score);

  const primary = ranked[0] || { h: 212, s: 0.58, l: 0.32, count: 1 };
  const hueDist = (a, b) => {
    const d = Math.abs(a - b) % 360;
    return d > 180 ? 360 - d : d;
  };

  // Only adopt a distinct secondary hue if it has substantial presence (>= 22% of primary area)
  const majorSecondary = ranked.find(
    (c) => hueDist(c.h, primary.h) > 32 && c.count >= primary.count * 0.22 && c.s > 0.22
  );

  const secondaryHue = majorSecondary ? majorSecondary.h : (primary.h + 14) % 360;
  const secondarySat = majorSecondary ? majorSecondary.s : primary.s;

  // Keep backdrop deep enough for crisp white lyric contrast while staying true to cover hue
  const deepRgb = hslToRgb(primary.h, clamp(primary.s * 0.82, 0.18, 0.72), 0.10);
  const midRgb = hslToRgb(primary.h, clamp(primary.s * 0.86, 0.20, 0.76), 0.20);
  const brightRgb = hslToRgb(secondaryHue, clamp(secondarySat * 0.88, 0.22, 0.76), 0.30);
  const accentRgb = hslToRgb(primary.h, clamp(primary.s, 0.45, 0.92), 0.64);

  return {
    bgDeep: toHex(deepRgb),
    bgMid: toHex(midRgb),
    bgBright: toHex(brightRgb),
    accent: toHex(accentRgb),
    accentRgb,
    accentSoft: `rgba(${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}, 0.30)`,
  };
}

function applyPalette(palette) {
  const root = document.documentElement.style;
  root.setProperty('--bg-deep', palette.bgDeep);
  root.setProperty('--bg-mid', palette.bgMid);
  root.setProperty('--bg-bright', palette.bgBright);
  root.setProperty('--accent', palette.accent);
  root.setProperty('--accent-soft', palette.accentSoft);
}

window.Aura = window.Aura || {};
window.Aura.extractPaletteFromUrl = extractPaletteFromUrl;
window.Aura.applyPalette = applyPalette;
})();
