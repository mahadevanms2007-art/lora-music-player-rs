(() => {
'use strict';

// Persistent IndexedDB store for offline tracks (audio + cover blobs + synced lyrics) and custom playlists.

const DB_NAME = 'aura_offline_v1';
const DB_VERSION = 1;
const STORE_TRACKS = 'tracks';
const STORE_META = 'meta';

function getDesktop() {
  if (!window.LoraDesktop) {
    throw new Error('LoraDesktop bridge is not loaded');
  }
  return window.LoraDesktop;
}

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_TRACKS)) {
        db.createObjectStore(STORE_TRACKS, { keyPath: 'id' });
      }
      if (!db.objectStoreNames.contains(STORE_META)) {
        db.createObjectStore(STORE_META, { keyPath: 'key' });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error('IndexedDB open failed'));
  });
}

async function urlToBlob(url) {
  if (!url) return null;
  try {
    const res = await fetch(url);
    if (!res.ok) return null;
    return await res.blob();
  } catch {
    return null;
  }
}

async function coverUrlToBlob(coverUrl) {
  if (!coverUrl) return null;
  const direct = await urlToBlob(coverUrl);
  if (direct) return direct;
  if (/^https:\/\//i.test(coverUrl) && window.LoraDesktop?.apiUrl) {
    try {
      const proxied = await window.LoraDesktop.apiUrl(
        `/api/cover?url=${encodeURIComponent(coverUrl)}`
      );
      return await urlToBlob(proxied);
    } catch {
      return null;
    }
  }
  return null;
}

function isLocalLoopbackHttp(url) {
  return /^http:\/\/127\.0\.0\.1:\d+\//i.test(String(url || ''));
}

function isProxyStreamUrl(url) {
  return /\/api\/ytm\/proxy\//i.test(String(url || ''));
}

function isBackendDownloadUrl(url) {
  return /^\/downloads\//i.test(String(url || '')) || /\/downloads\//i.test(String(url || ''));
}

function getBackendTrackKey(track) {
  if (!track) return '';
  if (typeof track.id === 'string' && track.id.startsWith('ytm-')) {
    return track.id;
  }
  if (track.videoId) {
    return `ytm-${track.videoId}`;
  }
  if (track.hasOfflineAudio && typeof track.id === 'string' && track.id.trim()) {
    return track.id.trim();
  }
  return '';
}

function safeTrackKey(raw) {
  const cleaned = String(raw || 'track')
    .replace(/[^a-zA-Z0-9_-]/g, '_')
    .slice(0, 80);
  return cleaned || 'track';
}

async function urlExistsHead(url) {
  if (!url) return false;
  try {
    const res = await fetch(url, { method: 'HEAD' });
    return res.ok;
  } catch {
    return false;
  }
}

async function resolveBackendCachedUrl(row) {
  const desktop = window.LoraDesktop;
  if (!desktop?.apiUrl) return '';
  const candidates = [];
  if (row.backendAudioPath && typeof row.backendAudioPath === 'string') {
    candidates.push(row.backendAudioPath);
  }
  const key = getBackendTrackKey(row);
  if (key) {
    const ext = String(row.fileExt || 'm4a').replace(/[^a-zA-Z0-9]/g, '').toLowerCase() || 'm4a';
    candidates.push(`/downloads/${safeTrackKey(key)}.${ext}`);
    if (ext !== 'm4a') candidates.push(`/downloads/${safeTrackKey(key)}.m4a`);
  }
  const seen = new Set();
  for (const path of candidates) {
    if (!path || seen.has(path)) continue;
    seen.add(path);
    try {
      const resolved = await desktop.apiUrl(path);
      if (resolved && (await urlExistsHead(resolved))) {
        return resolved;
      }
    } catch {
      // Continue trying fallback candidates
    }
  }
  return '';
}

async function fetchBackendAudio(track) {
  const desktop = getDesktop();
  const payload = {
    id: track.id,
    title: track.title,
    artist: track.artist,
    album: track.album || '',
    uri: track.uri || '',
    videoId: track.videoId || '',
    durationSec: track.durationSec || 0,
  };

  const data = await desktop.apiPost('/api/download', payload);
  if (!data || !data.audioUrl) {
    throw new Error(data?.error || 'Download did not return an audio URL');
  }
  const resolvedUrl = await desktop.apiUrl(data.audioUrl);
  // In Tauri desktop, serve persistently cached files directly from the Rust HTTP Range server
  // instead of duplicating 4-90 MB into IndexedDB and playing via blob:tauri://localhost/...
  let blob = null;
  if (!desktop.isTauri()) {
    blob = await urlToBlob(resolvedUrl);
    if (!blob) throw new Error('Failed to read downloaded audio stream');
  }
  return {
    blob,
    fileExt: data.fileExt || 'm4a',
    audioUrl: resolvedUrl,
    backendAudioPath: data.audioUrl,
  };
}

async function saveTrackOffline(track) {
  if (!track || !track.id) throw new Error('Invalid track');

  const desktop = getDesktop();
  let audioBlob = null;
  let backendAudioPath = '';
  let fileExt = track.fileExt || 'wav';
  const rawAudioUrl = String(track.audioUrl || '');

  if (rawAudioUrl && rawAudioUrl.startsWith('/downloads/')) {
    backendAudioPath = rawAudioUrl;
    const resolved = await desktop.apiUrl(rawAudioUrl);
    track.audioUrl = resolved;
    if (!desktop.isTauri()) audioBlob = await urlToBlob(resolved);
  } else if (rawAudioUrl && isLocalLoopbackHttp(rawAudioUrl)) {
    if (isProxyStreamUrl(rawAudioUrl) && track.source === 'ytm') {
      const dl = await fetchBackendAudio(track);
      audioBlob = dl.blob;
      fileExt = dl.fileExt;
      backendAudioPath = dl.backendAudioPath;
      track.audioUrl = dl.audioUrl;
      track.fileExt = fileExt;
      track.hasOfflineAudio = true;
    } else if (isBackendDownloadUrl(rawAudioUrl)) {
      const m = rawAudioUrl.match(/(\/downloads\/[^?#]+)/i);
      if (m) backendAudioPath = m[1];
      const resolved = await desktop.apiUrl(rawAudioUrl);
      track.audioUrl = resolved;
      if (!desktop.isTauri()) audioBlob = await urlToBlob(resolved);
    } else if (/\/api\/local-file\//i.test(rawAudioUrl)) {
      const resolved = await desktop.apiUrl(rawAudioUrl);
      audioBlob = await urlToBlob(resolved);
    }
  } else if (rawAudioUrl && !rawAudioUrl.startsWith('http://') && !rawAudioUrl.startsWith('https://')) {
    audioBlob = await urlToBlob(rawAudioUrl);
  } else if (rawAudioUrl && !isProxyStreamUrl(rawAudioUrl) && track.source !== 'ytm') {
    audioBlob = await urlToBlob(rawAudioUrl);
  }

  if (!audioBlob && !backendAudioPath && track.source === 'ytm') {
    const dl = await fetchBackendAudio(track);
    audioBlob = dl.blob;
    fileExt = dl.fileExt;
    backendAudioPath = dl.backendAudioPath;
    track.audioUrl = dl.audioUrl;
    track.fileExt = fileExt;
    track.hasOfflineAudio = true;
  }

  const coverBlob = await coverUrlToBlob(track.coverUrl);
  const hasAudio = Boolean(audioBlob || backendAudioPath);

  const record = {
    id: track.id,
    source: hasAudio ? 'offline' : track.source || 'local',
    videoId: track.videoId || (String(track.id).startsWith('ytm-') ? String(track.id).slice(4) : ''),
    uri: track.uri || '',
    title: track.title || 'Unknown Track',
    artist: track.artist || 'Unknown Artist',
    album: track.album || '',
    fileExt,
    durationSec: track.durationSec || 0,
    liked: Boolean(track.liked),
    lyrics: Array.isArray(track.lyrics) ? track.lyrics : [],
    audioBlob,
    backendAudioPath,
    coverBlob,
    hasOfflineAudio: hasAudio,
    savedAt: Date.now(),
  };

  const db = await openDb();
  await new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_TRACKS, 'readwrite');
    tx.objectStore(STORE_TRACKS).put(record);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
  db.close();
  return record;
}

async function removeOfflineTrack(id) {
  const db = await openDb();
  await new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_TRACKS, 'readwrite');
    tx.objectStore(STORE_TRACKS).delete(id);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
  db.close();
}

async function getAllOfflineTracks() {
  const db = await openDb();
  const rows = await new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_TRACKS, 'readonly');
    const req = tx.objectStore(STORE_TRACKS).getAll();
    req.onsuccess = () => resolve(req.result || []);
    req.onerror = () => reject(req.error);
  });
  db.close();

  return Promise.all(
    rows.map(async (row) => {
      // Prefer Rust HTTP Range /downloads/ URL over blob:tauri://localhost/... on desktop
      const backendUrl = await resolveBackendCachedUrl(row);
      const audioUrl = backendUrl || (row.audioBlob ? URL.createObjectURL(row.audioBlob) : '');
      const hasAudio = Boolean(audioUrl);
      const inferredVid =
        row.videoId || (String(row.id || '').startsWith('ytm-') ? String(row.id).slice(4) : '');
      return {
        id: row.id,
        source: hasAudio ? 'offline' : row.source || 'offline',
        videoId: inferredVid,
        uri: row.uri || '',
        title: row.title,
        artist: row.artist,
        album: row.album || '',
        fileExt: row.fileExt || 'm4a',
        durationSec: row.durationSec || 0,
        liked: Boolean(row.liked),
        lyrics: Array.isArray(row.lyrics) ? row.lyrics : [],
        coverUrl: row.coverBlob ? URL.createObjectURL(row.coverBlob) : '',
        audioUrl,
        backendAudioPath: row.backendAudioPath || '',
        hasOfflineAudio: hasAudio,
        savedAt: row.savedAt || 0,
      };
    })
  );
}

async function saveCustomPlaylists(playlists, libraryTracks = []) {
  const trackById = new Map();
  if (Array.isArray(libraryTracks)) {
    libraryTracks.forEach((t) => {
      if (t && t.id) trackById.set(t.id, t);
    });
  }

  const clean = (playlists || [])
    .filter((p) => !p.system && !p.spotifyId?.startsWith?.('legacy:'))
    .map((p) => {
      const ids = Array.isArray(p.trackIds) ? p.trackIds : [];
      const tracks = [];
      const existingTracks = Array.isArray(p.tracks) ? p.tracks : [];
      const existingMap = new Map(existingTracks.filter((t) => t?.id).map((t) => [t.id, t]));
      for (const id of ids) {
        const t = trackById.get(id) || existingMap.get(id);
        if (!t || (!t.videoId && t.source !== 'ytm' && t.source !== 'spotify')) continue;
        tracks.push({
          id: t.id,
          source: t.source || 'ytm',
          videoId: t.videoId || '',
          uri: t.uri || '',
          title: t.title || 'Unknown Track',
          artist: t.artist || 'Unknown Artist',
          album: t.album || '',
          durationSec: t.durationSec || 0,
          coverUrl: t.coverUrl || '',
          fileExt: t.fileExt || 'm4a',
        });
      }
      return {
        id: p.id,
        name: p.name,
        sourceUrl: p.sourceUrl || '',
        coverUrl: p.coverUrl || '',
        trackIds: ids,
        tracks,
      };
    });

  const db = await openDb();
  await new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_META, 'readwrite');
    tx.objectStore(STORE_META).put({ key: 'custom_playlists', value: clean });
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
  db.close();
}

async function loadCustomPlaylists() {
  const db = await openDb();
  const row = await new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_META, 'readonly');
    const req = tx.objectStore(STORE_META).get('custom_playlists');
    req.onsuccess = () => resolve(req.result || null);
    req.onerror = () => reject(req.error);
  });
  db.close();
  return Array.isArray(row?.value) ? row.value : [];
}

function triggerAnchorDownload(url, suggestedName) {
  if (!url) return false;
  const a = document.createElement('a');
  a.href = url;
  a.download = suggestedName;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  return true;
}

function downloadTrackFileToDisk(track) {
  if (!track || track.source === 'spotify' || !track.audioUrl) {
    return false;
  }
  const safeName = (track.title || 'track').replace(/[\\/:*?"<>|]/g, '_');
  const ext = (track.fileExt || 'm4a').replace(/[^a-zA-Z0-9]/g, '') || 'm4a';
  const suggestedName = `${safeName}.${ext}`;

  const desktop = window.LoraDesktop;
  const trackKey = getBackendTrackKey(track);
  if (desktop?.isTauri() && trackKey) {
    return desktop
      .exportTrackFile(trackKey, suggestedName)
      .then((savedPath) => {
        if (savedPath) {
          desktop.toast(`Exported "${track.title || 'track'}"`, 'success');
          return true;
        }
        return false;
      })
      .catch(() => {
        // Fall back cleanly to anchor download for blob/local URLs
        return triggerAnchorDownload(track.audioUrl, suggestedName);
      });
  }

  return triggerAnchorDownload(track.audioUrl, suggestedName);
}

window.Aura = window.Aura || {};
window.Aura.OfflineStore = {
  saveTrackOffline,
  removeOfflineTrack,
  getAllOfflineTracks,
  saveCustomPlaylists,
  loadCustomPlaylists,
  downloadTrackFileToDisk,
};
})();
