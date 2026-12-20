(() => {
'use strict';

// Persistent Monthly & Yearly Listening Tracker + Canvas Charts (Playtime, Top Songs, Top Artists, Top Genres).

const STORAGE_KEY = 'aura_listening_stats_v1';
const MONTH_NAMES = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const GENRE_COLORS = ['#5cb8ff', '#3ee8b5', '#ff6384', '#ffb347', '#a78bfa', '#38bdf8', '#f472b6', '#94a3b8'];

const runtimeTrackCovers = new Map();
const runtimeArtistCovers = new Map();
const thumbInFlight = new Set();

function persistSmallCover(trackId, artistName, coverUrl) {
  if (!coverUrl || !coverUrl.startsWith('blob:')) return;
  const key = `${trackId}|${artistName}`;
  if (thumbInFlight.has(key)) return;
  thumbInFlight.add(key);

  const img = new Image();
  img.onload = () => {
    try {
      const c = document.createElement('canvas');
      c.width = 64;
      c.height = 64;
      c.getContext('2d').drawImage(img, 0, 0, 64, 64);
      const dataUrl = c.toDataURL('image/jpeg', 0.8);
      runtimeTrackCovers.set(trackId, dataUrl);
      if (artistName) runtimeArtistCovers.set(artistName, dataUrl);

      [store.all, ...Object.values(store.months), ...Object.values(store.years)].forEach((b) => {
        if (b?.tracks?.[trackId] && !b.tracks[trackId].coverUrl) {
          b.tracks[trackId].coverUrl = dataUrl;
        }
        if (artistName && b?.artists?.[artistName] !== undefined) {
          b.artistCovers = b.artistCovers || {};
          if (!b.artistCovers[artistName]) b.artistCovers[artistName] = dataUrl;
        }
      });
      saveStore();
    } catch { }
  };
  img.src = coverUrl;
}

function emptyBucket() {
  return { seconds: 0, plays: 0, tracks: {}, artists: {}, artistCovers: {}, genres: {} };
}

function loadStore() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') {
        return {
          days: parsed.days || {},
          months: parsed.months || {},
          years: parsed.years || {},
          all: parsed.all || emptyBucket(),
          searches: Array.isArray(parsed.searches) ? parsed.searches : [],
          recents: Array.isArray(parsed.recents) ? parsed.recents : [],
        };
      }
    }
  } catch { }
  return { days: {}, months: {}, years: {}, all: emptyBucket(), searches: [], recents: [] };
}

let store = loadStore();
let dirtySinceFlush = 0;

function saveStore() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
    dirtySinceFlush = 0;
  } catch { }
}

function getDateKeys(date = new Date()) {
  const y = String(date.getFullYear());
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return { day: `${y}-${m}-${d}`, month: `${y}-${m}`, year: y };
}

function inferGenre(track) {
  if (track?.genre && track.genre.trim()) return track.genre.trim();
  const hay = `${track?.title || ''} ${track?.artist || ''} ${track?.album || ''}`.toLowerCase();
  if (/miku|teto|vocaloid|kagamine|gumi|luka|deko\*27|deco\*27|pinocchiop|tak/.test(hay)) return 'Vocaloid';
  if (/touhou|東方|bad apple|zun|breakcore|dnb|drum/.test(hay)) return 'Electronic / Breakcore';
  if (/synthwave|retrowave|midnight|horizon|circuit|edm|house|techno|trance/.test(hay)) return 'Electronic';
  if (/rock|metal|hard rock|guitar|punk|bleach|opening|li[sa]|king gnu/.test(hay)) return 'Rock / Anime';
  if (/lo-fi|lofi|chill|rain|ambient|piano|nocturne|jazz|persona|lotus juice|azumi/.test(hay)) return 'Chill / Jazz';
  if (/rap|hip-hop|hip hop|trap|drill/.test(hay)) return 'Hip-Hop';
  if (/[\u3040-\u30ff\u4e00-\u9faf]/.test(hay) || /yoasobi|ado|creepy nuts|zutomayo|vaundy|kawaii/.test(hay)) return 'J-Pop';
  return 'Pop';
}

function touchBucket(bucket, track, secDelta, playDelta) {
  bucket.seconds = (bucket.seconds || 0) + secDelta;
  bucket.plays = (bucket.plays || 0) + playDelta;

  const tid = track.id || `${track.title}_${track.artist}`;
  const artistName = (track.artist || 'Unknown Artist').split(',')[0].trim() || 'Unknown Artist';
  const rawCover = track.coverUrl || '';
  if (rawCover) {
    runtimeTrackCovers.set(tid, rawCover);
    runtimeArtistCovers.set(artistName, rawCover);
    if (rawCover.startsWith('blob:')) {
      persistSmallCover(tid, artistName, rawCover);
    }
  }
  const storableCover = rawCover && !rawCover.startsWith('blob:') ? rawCover : (runtimeTrackCovers.get(tid) || '');

  if (!bucket.tracks[tid]) {
    bucket.tracks[tid] = {
      id: tid,
      title: track.title || 'Unknown Track',
      artist: track.artist || 'Unknown Artist',
      genre: inferGenre(track),
      coverUrl: storableCover.startsWith('blob:') ? '' : storableCover,
      seconds: 0,
      plays: 0,
    };
  }
  const tEntry = bucket.tracks[tid];
  tEntry.seconds += secDelta;
  tEntry.plays += playDelta;
  if (!tEntry.coverUrl && storableCover && !storableCover.startsWith('blob:')) {
    tEntry.coverUrl = storableCover;
  }

  bucket.artists[artistName] = (bucket.artists[artistName] || 0) + secDelta;
  bucket.artistCovers = bucket.artistCovers || {};
  if (!bucket.artistCovers[artistName] && storableCover && !storableCover.startsWith('blob:')) {
    bucket.artistCovers[artistName] = storableCover;
  }

  const genreName = inferGenre(track);
  bucket.genres[genreName] = (bucket.genres[genreName] || 0) + secDelta;
}

function ensurePeriodBuckets(keys) {
  if (!store.months[keys.month]) store.months[keys.month] = emptyBucket();
  if (!store.years[keys.year]) store.years[keys.year] = emptyBucket();
}

function recordSearchQuery(query) {
  const q = String(query || '').trim();
  if (!q) return;
  const list = Array.isArray(store.searches) ? store.searches : [];
  const lower = q.toLowerCase();
  const filtered = list.filter((entry) => String(entry?.query || '').toLowerCase() !== lower);
  filtered.unshift({ query: q, ts: Date.now() });
  store.searches = filtered.slice(0, 25);
  saveStore();
}

function getRecentSearches() {
  return (Array.isArray(store.searches) ? store.searches : []).map((s) => s.query).filter(Boolean);
}

function getRecentTracks() {
  return (Array.isArray(store.recents) ? store.recents : []).map((t) => ({
    ...t,
    coverUrl: t.coverUrl || runtimeTrackCovers.get(t.id) || '',
  }));
}

function getDashboardSeeds() {
  const summary = getSummary('all');
  return {
    topArtists: (summary.topArtists || []).map((a) => a.name).slice(0, 5),
    topGenres: (summary.topGenres || []).map((g) => g.name).slice(0, 4),
    topTracks: (summary.topTracks || []).slice(0, 6).map((t) => ({
      title: t.title,
      artist: t.artist,
      genre: t.genre || inferGenre(t),
      videoId: typeof t.id === 'string' && t.id.startsWith('ytm-') ? t.id.slice(4) : '',
    })),
    recentSearches: getRecentSearches().slice(0, 8),
    recentTracks: getRecentTracks().slice(0, 8).map((t) => ({
      title: t.title,
      artist: t.artist,
      genre: t.genre || inferGenre(t),
      videoId: t.videoId || (typeof t.id === 'string' && t.id.startsWith('ytm-') ? t.id.slice(4) : ''),
    })),
  };
}

function recordPlayStart(track) {
  if (!track) return;
  const keys = getDateKeys();
  ensurePeriodBuckets(keys);
  touchBucket(store.months[keys.month], track, 0, 1);
  touchBucket(store.years[keys.year], track, 0, 1);
  touchBucket(store.all, track, 0, 1);

  const tid = track.id || `${track.title}_${track.artist}`;
  const rawCover = track.coverUrl || '';
  const storableCover = rawCover && !rawCover.startsWith('blob:') ? rawCover : (runtimeTrackCovers.get(tid) || '');
  const list = Array.isArray(store.recents) ? store.recents : [];
  const filtered = list.filter((r) => r.id !== tid);
  filtered.unshift({
    id: tid,
    videoId: track.videoId || (typeof tid === 'string' && tid.startsWith('ytm-') ? tid.slice(4) : ''),
    title: track.title || 'Unknown Track',
    artist: track.artist || 'Unknown Artist',
    album: track.album || '',
    genre: inferGenre(track),
    coverUrl: storableCover.startsWith('blob:') ? '' : storableCover,
    durationSec: track.durationSec || 0,
    playedAt: Date.now(),
  });
  store.recents = filtered.slice(0, 18);
  saveStore();
}

function recordTick(track, dtSeconds) {
  if (!track || !Number.isFinite(dtSeconds) || dtSeconds <= 0) return;
  const keys = getDateKeys();
  ensurePeriodBuckets(keys);
  store.days[keys.day] = (store.days[keys.day] || 0) + dtSeconds;
  touchBucket(store.months[keys.month], track, dtSeconds, 0);
  touchBucket(store.years[keys.year], track, dtSeconds, 0);
  touchBucket(store.all, track, dtSeconds, 0);

  dirtySinceFlush += dtSeconds;
  if (dirtySinceFlush >= 3) {
    saveStore();
  }
}

function flush() {
  if (dirtySinceFlush > 0) saveStore();
}

function resetStats() {
  store = { days: {}, months: {}, years: {}, all: emptyBucket(), searches: [], recents: [] };
  saveStore();
}

function formatDurationHuman(sec) {
  const s = Math.max(0, Math.floor(sec || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${rem}s`;
  return `${rem}s`;
}

function getAvailableMonths() {
  const keys = new Set(Object.keys(store.months));
  keys.add(getDateKeys().month);
  return [...keys].sort().reverse();
}

function getAvailableYears() {
  const keys = new Set(Object.keys(store.years));
  keys.add(getDateKeys().year);
  return [...keys].sort().reverse();
}

function getSummary(mode, periodKey) {
  let bucket;
  if (mode === 'month') bucket = store.months[periodKey] || emptyBucket();
  else if (mode === 'year') bucket = store.years[periodKey] || emptyBucket();
  else bucket = store.all || emptyBucket();

  const trackList = Object.values(bucket.tracks || {});
  const topTracks = trackList
    .sort((a, b) => b.seconds - a.seconds || b.plays - a.plays)
    .slice(0, 7)
    .map((t) => ({
      ...t,
      coverUrl: t.coverUrl || runtimeTrackCovers.get(t.id) || '',
    }));

  const artistCovers = bucket.artistCovers || {};
  const topArtists = Object.entries(bucket.artists || {})
    .map(([name, seconds]) => {
      const fromTrack = trackList.find(
        (t) => ((t.artist || '').split(',')[0].trim() === name) && (t.coverUrl || runtimeTrackCovers.get(t.id))
      );
      const coverUrl =
        artistCovers[name] ||
        runtimeArtistCovers.get(name) ||
        fromTrack?.coverUrl ||
        (fromTrack ? runtimeTrackCovers.get(fromTrack.id) : '') ||
        '';
      return { name, seconds, coverUrl };
    })
    .sort((a, b) => b.seconds - a.seconds)
    .slice(0, 7);

  const topGenres = Object.entries(bucket.genres || {})
    .map(([name, seconds]) => ({ name, seconds }))
    .sort((a, b) => b.seconds - a.seconds)
    .slice(0, 6);

  return {
    seconds: bucket.seconds || 0,
    plays: bucket.plays || 0,
    topTracks,
    topArtists,
    topGenres,
  };
}

function buildTimeSeries(mode, periodKey) {
  if (mode === 'month') {
    const [yStr, mStr] = periodKey.split('-');
    const year = parseInt(yStr, 10);
    const month = parseInt(mStr, 10);
    const daysInMonth = new Date(year, month, 0).getDate();
    const out = [];
    for (let d = 1; d <= daysInMonth; d++) {
      const k = `${yStr}-${mStr}-${String(d).padStart(2, '0')}`;
      out.push({ label: d === 1 || d % 5 === 0 ? String(d) : '', value: (store.days[k] || 0) / 60 });
    }
    return { unit: 'min', series: out };
  }

  if (mode === 'year') {
    const out = [];
    for (let m = 1; m <= 12; m++) {
      const k = `${periodKey}-${String(m).padStart(2, '0')}`;
      out.push({ label: MONTH_NAMES[m - 1], value: (store.months[k]?.seconds || 0) / 60 });
    }
    return { unit: 'min', series: out };
  }

  const keys = Object.keys(store.months).sort();
  if (keys.length === 0) {
    const nowKey = getDateKeys().month;
    return { unit: 'min', series: [{ label: nowKey, value: 0 }] };
  }
  return {
    unit: 'min',
    series: keys.slice(-12).map((k) => ({ label: k.slice(2), value: (store.months[k]?.seconds || 0) / 60 })),
  };
}

function drawPlaytimeChart(canvas, mode, periodKey, accentHex) {
  if (!canvas) return;
  const rect = canvas.getBoundingClientRect();
  const width = Math.max(260, rect.width || 500);
  const height = Math.max(150, rect.height || 180);
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);

  const { series } = buildTimeSeries(mode, periodKey);
  const maxVal = Math.max(1, ...series.map((s) => s.value));
  const padL = 34;
  const padR = 12;
  const padT = 14;
  const padB = 26;
  const plotW = width - padL - padR;
  const plotH = height - padT - padB;

  // Grid lines
  ctx.strokeStyle = 'rgba(255,255,255,0.08)';
  ctx.lineWidth = 1;
  ctx.fillStyle = 'rgba(255,255,255,0.45)';
  ctx.font = '10px "Segoe UI", sans-serif';
  ctx.textAlign = 'right';
  for (let i = 0; i <= 3; i++) {
    const y = padT + (plotH * i) / 3;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(width - padR, y);
    ctx.stroke();
    const labelVal = Math.round(maxVal * (1 - i / 3));
    ctx.fillText(`${labelVal}m`, padL - 6, y + 3);
  }

  const slot = plotW / Math.max(1, series.length);
  const barW = Math.max(4, Math.min(28, slot * 0.62));
  ctx.textAlign = 'center';

  series.forEach((pt, idx) => {
    const x = padL + idx * slot + (slot - barW) / 2;
    const h = pt.value > 0 ? Math.max(3, (pt.value / maxVal) * plotH) : 2;
    const y = padT + plotH - h;

    ctx.fillStyle = pt.value > 0 ? (accentHex || '#5cb8ff') : 'rgba(255,255,255,0.12)';
    ctx.beginPath();
    ctx.roundRect(x, y, barW, h, 3);
    ctx.fill();

    if (pt.label) {
      ctx.fillStyle = 'rgba(255,255,255,0.55)';
      ctx.fillText(pt.label, x + barW / 2, height - 8);
    }
  });
}

function getListeningStreak() {
  const days = store.days || {};
  const today = new Date();
  let streak = 0;
  for (let i = 0; i < 365; i++) {
    const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - i);
    const key = getDateKeys(d).day;
    if ((days[key] || 0) >= 10) {
      streak++;
    } else if (i === 0) {
      // Today may not have 10s yet; check yesterday onward
      continue;
    } else {
      break;
    }
  }
  return streak;
}

function normalizeBucket(raw) {
  const b = raw && typeof raw === 'object' ? raw : {};
  return {
    seconds: Number.isFinite(Number(b.seconds)) ? Number(b.seconds) : 0,
    plays: Number.isFinite(Number(b.plays)) ? Number(b.plays) : 0,
    tracks: b.tracks && typeof b.tracks === 'object' ? b.tracks : {},
    artists: b.artists && typeof b.artists === 'object' ? b.artists : {},
    artistCovers: b.artistCovers && typeof b.artistCovers === 'object' ? b.artistCovers : {},
    genres: b.genres && typeof b.genres === 'object' ? b.genres : {},
  };
}

function normalizeStore(raw) {
  const src = raw && typeof raw === 'object' ? raw : {};
  const months = {};
  if (src.months && typeof src.months === 'object') {
    for (const [k, v] of Object.entries(src.months)) months[k] = normalizeBucket(v);
  }
  const years = {};
  if (src.years && typeof src.years === 'object') {
    for (const [k, v] of Object.entries(src.years)) years[k] = normalizeBucket(v);
  }
  return {
    days: src.days && typeof src.days === 'object' ? { ...src.days } : {},
    months,
    years,
    all: normalizeBucket(src.all),
    searches: Array.isArray(src.searches) ? src.searches.slice(0, 25) : [],
    recents: Array.isArray(src.recents) ? src.recents.slice(0, 18) : [],
  };
}

function deepCloneJson(obj) {
  try {
    return JSON.parse(JSON.stringify(obj));
  } catch {
    return null;
  }
}

function exportStateSnapshot() {
  const cloned = deepCloneJson(store) || {
    days: {},
    months: {},
    years: {},
    all: emptyBucket(),
    searches: [],
    recents: [],
  };
  return {
    version: 1,
    exportedAt: Date.now(),
    ...cloned,
  };
}

function mergeBucketMax(dst, src) {
  const out = normalizeBucket(dst);
  const inc = normalizeBucket(src);
  out.seconds = Math.max(out.seconds, inc.seconds);
  out.plays = Math.max(out.plays, inc.plays);
  for (const [tid, entry] of Object.entries(inc.tracks)) {
    if (!entry || typeof entry !== 'object') continue;
    if (!out.tracks[tid]) {
      out.tracks[tid] = { ...entry };
    } else {
      out.tracks[tid].seconds = Math.max(Number(out.tracks[tid].seconds) || 0, Number(entry.seconds) || 0);
      out.tracks[tid].plays = Math.max(Number(out.tracks[tid].plays) || 0, Number(entry.plays) || 0);
      if (!out.tracks[tid].coverUrl && entry.coverUrl) out.tracks[tid].coverUrl = entry.coverUrl;
    }
  }
  for (const [name, sec] of Object.entries(inc.artists)) {
    out.artists[name] = Math.max(Number(out.artists[name]) || 0, Number(sec) || 0);
  }
  for (const [name, cover] of Object.entries(inc.artistCovers)) {
    if (!out.artistCovers[name] && cover) out.artistCovers[name] = cover;
  }
  for (const [genre, sec] of Object.entries(inc.genres)) {
    out.genres[genre] = Math.max(Number(out.genres[genre]) || 0, Number(sec) || 0);
  }
  return out;
}

function importStateSnapshot(data, options = {}) {
  const candidate = data && typeof data === 'object' && data.stats && typeof data.stats === 'object'
    ? data.stats
    : data;
  if (!candidate || typeof candidate !== 'object') return false;

  const hasShape =
    'days' in candidate ||
    'months' in candidate ||
    'years' in candidate ||
    'all' in candidate ||
    'searches' in candidate ||
    'recents' in candidate;
  if (!hasShape) return false;

  const incoming = normalizeStore(deepCloneJson(candidate));
  if (options?.merge) {
    const merged = normalizeStore(deepCloneJson(store));
    for (const [day, sec] of Object.entries(incoming.days)) {
      merged.days[day] = Math.max(Number(merged.days[day]) || 0, Number(sec) || 0);
    }
    for (const [m, bucket] of Object.entries(incoming.months)) {
      merged.months[m] = mergeBucketMax(merged.months[m], bucket);
    }
    for (const [y, bucket] of Object.entries(incoming.years)) {
      merged.years[y] = mergeBucketMax(merged.years[y], bucket);
    }
    merged.all = mergeBucketMax(merged.all, incoming.all);

    const seenSearches = new Set();
    merged.searches = [...merged.searches, ...incoming.searches]
      .sort((a, b) => (Number(b?.ts) || 0) - (Number(a?.ts) || 0))
      .filter((entry) => {
        const key = String(entry?.query || '').trim().toLowerCase();
        if (!key || seenSearches.has(key)) return false;
        seenSearches.add(key);
        return true;
      })
      .slice(0, 25);

    const seenRecents = new Set();
    merged.recents = [...merged.recents, ...incoming.recents]
      .sort((a, b) => (Number(b?.playedAt) || 0) - (Number(a?.playedAt) || 0))
      .filter((entry) => {
        const key = String(entry?.id || '').trim();
        if (!key || seenRecents.has(key)) return false;
        seenRecents.add(key);
        return true;
      })
      .slice(0, 18);

    store = merged;
  } else {
    store = incoming;
  }

  saveStore();
  return true;
}

window.addEventListener('beforeunload', flush);

window.Aura = window.Aura || {};
window.Aura.StatsTracker = {
  inferGenre,
  recordPlayStart,
  recordTick,
  recordSearchQuery,
  getRecentSearches,
  getRecentTracks,
  getDashboardSeeds,
  getListeningStreak,
  flush,
  resetStats,
  formatDurationHuman,
  getDateKeys,
  getAvailableMonths,
  getAvailableYears,
  getSummary,
  drawPlaytimeChart,
  exportStateSnapshot,
  importStateSnapshot,
};
})();
