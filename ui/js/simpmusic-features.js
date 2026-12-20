(() => {
'use strict';

// SimpMusic feature suite: YouTube Music API, SponsorBlock, 10-band EQ presets, Multi-source lyrics & translation.

const EQ_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const EQ_LABELS = ['32', '64', '125', '250', '500', '1K', '2K', '4K', '8K', '16K'];

const EQ_PRESETS = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  'Bass Boost': [6, 5.5, 4.5, 2.5, 1, 0, 0, 0.5, 1, 1.5],
  Pop: [-1.5, -1, 1.5, 3, 4, 3, 1, -0.5, -1, -1],
  Rock: [4.5, 3.5, 2, -1, -1.5, 0.5, 2.5, 3.5, 4, 4.5],
  'J-Pop / Anime': [3, 2, 0.5, -0.5, 1, 2.5, 3.5, 3, 4, 3.5],
  Electronic: [5, 4, 1.5, 0, -1.5, 1, 2, 3.5, 4.5, 5],
  Vocal: [-2, -2, -1, 1, 3.5, 4.5, 4, 2.5, 1, 0],
  Acoustic: [3.5, 2.5, 1.5, 0.5, 1.5, 1.5, 2.5, 3, 2.5, 1.5],
};

const STORAGE_EQ_KEY = 'aura_eq_gains_v1';
const STORAGE_EQ_PRESET_KEY = 'aura_eq_preset_v1';

function getDesktop() {
  if (!window.LoraDesktop) {
    throw new Error('LoraDesktop bridge is not loaded');
  }
  return window.LoraDesktop;
}

function apiGet(path) {
  return getDesktop().apiGet(path);
}

function apiPost(path, body) {
  return getDesktop().apiPost(path, body);
}

async function fetchYtmDashboard(seeds) {
  return apiPost('/api/ytm/dashboard', seeds);
}

async function fetchYtmAlbum(browseId) {
  const data = await apiGet(`/api/ytm/album/${encodeURIComponent(browseId)}`);
  return data.tracks || [];
}

async function fetchYtmHome() {
  const data = await apiGet('/api/ytm/home');
  return data.tracks || [];
}

async function searchYtmSongs(query) {
  const data = await apiGet(`/api/ytm/search?q=${encodeURIComponent(query)}`);
  return data.tracks || [];
}

async function resolveYtmStream(videoId) {
  const desktop = getDesktop();
  const data = await desktop.apiGet(`/api/ytm/stream/${encodeURIComponent(videoId)}`);
  if (data?.audioUrl) {
    if (
      data.audioUrl.startsWith('/') ||
      /^http:\/\/127\.0\.0\.1:48124(\/|$)/i.test(data.audioUrl)
    ) {
      data.audioUrl = await desktop.apiUrl(data.audioUrl);
    }
  }
  return data;
}

const _artistCoverCache = new Map();

async function fetchYtmArtistCover(name) {
  const key = String(name || '').trim().toLowerCase();
  if (!key || navigator.onLine === false) return '';
  if (_artistCoverCache.has(key)) return _artistCoverCache.get(key);
  try {
    const data = await apiGet(`/api/ytm/artist_cover?name=${encodeURIComponent(name)}`);
    const url = data.coverUrl || '';
    _artistCoverCache.set(key, url);
    return url;
  } catch {
    return '';
  }
}

async function preloadYtmStream(videoId) {
  if (!videoId || navigator.onLine === false) return;
  try {
    await apiGet(`/api/ytm/preload/${encodeURIComponent(videoId)}`);
  } catch {
    // Silent background warmup failure should never surface
  }
}

async function fetchYtmRadio(videoId) {
  const data = await apiGet(`/api/ytm/radio/${encodeURIComponent(videoId)}`);
  return data.tracks || [];
}

async function fetchMultiSourceLyrics(title, artist, album, durationSec) {
  const { parseLrc } = window.Aura;

  // 1. Rust backend first (disk .lrc cache + LRCLIB + NetEase, CORS-free)
  try {
    const params = new URLSearchParams({
      title: title || '',
      artist: artist || '',
    });
    if (album) params.set('album', album);
    if (durationSec > 0) params.set('duration', String(Math.round(durationSec)));
    const data = await apiGet(`/api/lyrics?${params.toString()}`);
    if (data && data.lrc) {
      return parseLrc(data.lrc);
    }
    if (data && data.ok === true) {
      return [];
    }
  } catch {
    // Backend unreachable; fall back to direct LRCLIB
  }

  // 2. Direct LRCLIB fallback
  try {
    const params = new URLSearchParams({
      track_name: title || '',
      artist_name: (artist || '').split(',')[0].trim(),
    });
    if (album) params.set('album_name', album);
    if (durationSec > 0) params.set('duration', String(Math.round(durationSec)));
    const res = await fetch(`https://lrclib.net/api/get?${params.toString()}`);
    if (res.ok) {
      const data = await res.json();
      if (data.syncedLyrics) return parseLrc(data.syncedLyrics);
      if (data.plainLyrics) return parseLrc(data.plainLyrics);
    }
  } catch {
    // Ignore
  }
  return [];
}

function normalizeSponsorSegments(items) {
  if (!Array.isArray(items)) return [];
  return items
    .map((s) => {
      if (Array.isArray(s?.segment) && s.segment.length === 2) {
        return {
          start: Number(s.segment[0]),
          end: Number(s.segment[1]),
          category: s.category || 'skip',
        };
      }
      if (s && Number.isFinite(Number(s.start)) && Number.isFinite(Number(s.end))) {
        return {
          start: Number(s.start),
          end: Number(s.end),
          category: s.category || 'skip',
        };
      }
      return null;
    })
    .filter((s) => s && Number.isFinite(s.start) && Number.isFinite(s.end) && s.end > s.start)
    .sort((a, b) => a.start - b.start);
}

async function fetchSponsorBlockSegments(videoId) {
  if (!videoId || navigator.onLine === false) return [];

  // 1. Rust backend proxy first (CORS-free)
  try {
    const data = await apiGet(`/api/sponsorblock/${encodeURIComponent(videoId)}`);
    const raw = Array.isArray(data) ? data : data?.segments;
    return normalizeSponsorSegments(raw);
  } catch {
    // Backend unreachable; fall back to direct SponsorBlock API
  }

  // 2. Direct SponsorBlock fallback
  try {
    const cats = encodeURIComponent(
      JSON.stringify(['music_offtopic', 'intro', 'outro', 'sponsor', 'selfpromo'])
    );
    const res = await fetch(
      `https://sponsor.ajay.app/api/skipSegments?videoID=${encodeURIComponent(videoId)}&categories=${cats}`
    );
    if (!res.ok) return [];
    const items = await res.json();
    return normalizeSponsorSegments(items);
  } catch {
    return [];
  }
}

function applyTranslatedLines(batch, translatedLines) {
  if (!Array.isArray(translatedLines)) return false;
  let applied = false;
  batch.forEach((line, idx) => {
    const tr = String(translatedLines[idx] || '').trim();
    if (tr && tr.toLowerCase() !== line.primary.trim().toLowerCase()) {
      line.secondary = tr;
      applied = true;
    }
  });
  return applied;
}

async function translateLyricsIfNeeded(lines, targetLang = 'en') {
  if (!Array.isArray(lines) || lines.length === 0) return lines;
  if (lines.some((l) => l.secondary)) return lines; // Already bilingual
  if (navigator.onLine === false) return lines;

  const batch = lines.slice(0, 60);
  const texts = batch.map((l) => l.primary);
  const lang = String(targetLang || 'en').replace(/[^a-zA-Z-]/g, '') || 'en';

  // 1. Rust backend proxy first (CORS-free)
  try {
    const data = await apiPost('/api/translate', {
      lines: texts,
      targetLang: lang,
    });
    const out = Array.isArray(data?.translated)
      ? data.translated
      : Array.isArray(data?.translations)
      ? data.translations
      : Array.isArray(data?.lines)
      ? data.lines
      : null;
    if (out) {
      applyTranslatedLines(batch, out);
      return lines;
    }
  } catch {
    // Backend unreachable; fall back to direct translate endpoint
  }

  // 2. Direct translate fallback
  try {
    const joined = texts.join('\n');
    const url =
      `https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=${encodeURIComponent(lang)}&dt=t&q=` +
      encodeURIComponent(joined);
    const res = await fetch(url);
    if (!res.ok) return lines;
    const data = await res.json();
    const translatedText = Array.isArray(data?.[0])
      ? data[0].map((part) => part[0]).join('')
      : '';
    applyTranslatedLines(batch, translatedText.split('\n'));
  } catch {
    // Translation unavailable
  }
  return lines;
}

function fetchToolStatus() {
  return getDesktop().getToolStatus();
}

function installYtdlp() {
  return getDesktop().installYtdlp();
}

function loadSavedEqGains() {
  try {
    const raw = localStorage.getItem(STORAGE_EQ_KEY);
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr) && arr.length === EQ_FREQS.length) {
        return arr.map((v) => Math.max(-12, Math.min(12, Number(v) || 0)));
      }
    }
  } catch { }
  return [...EQ_PRESETS.Flat];
}

function saveEqState(gains, presetName) {
  try {
    localStorage.setItem(STORAGE_EQ_KEY, JSON.stringify(gains));
    if (presetName) localStorage.setItem(STORAGE_EQ_PRESET_KEY, presetName);
  } catch { }
}

function getSavedPresetName() {
  return localStorage.getItem(STORAGE_EQ_PRESET_KEY) || 'Flat';
}

window.Aura = window.Aura || {};
window.Aura.SimpMusic = {
  EQ_FREQS,
  EQ_LABELS,
  EQ_PRESETS,
  loadSavedEqGains,
  saveEqState,
  getSavedPresetName,
  fetchYtmHome,
  fetchYtmDashboard,
  fetchYtmAlbum,
  fetchYtmArtistCover,
  searchYtmSongs,
  resolveYtmStream,
  preloadYtmStream,
  fetchYtmRadio,
  fetchMultiSourceLyrics,
  fetchSponsorBlockSegments,
  translateLyricsIfNeeded,
  fetchToolStatus,
  installYtdlp,
};
})();
