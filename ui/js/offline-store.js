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
  const blob = await urlToBlob(resolvedUrl);
  if (!blob) throw new Error('Failed to read downloaded audio stream');
  return { blob, fileExt: data.fileExt || 'm4a', audioUrl: resolvedUrl };
}

async function saveTrackOffline(track) {
  if (!track || !track.id) throw new Error('Invalid track');

  const desktop = getDesktop();
  let audioBlob = null;
  let fileExt = track.fileExt || 'wav';
  const rawAudioUrl = String(track.audioUrl || '');

  if (rawAudioUrl && rawAudioUrl.startsWith('/downloads/')) {
    const resolved = await desktop.apiUrl(rawAudioUrl);
    audioBlob = await urlToBlob(resolved);
  } else if (rawAudioUrl && isLocalLoopbackHttp(rawAudioUrl)) {
    if (isProxyStreamUrl(rawAudioUrl) && track.source === 'ytm') {
      const dl = await fetchBackendAudio(track);
      audioBlob = dl.blob;
      fileExt = dl.fileExt;
      track.audioUrl = URL.createObjectURL(audioBlob);
      track.fileExt = fileExt;
      track.hasOfflineAudio = true;
    } else if (isBackendDownloadUrl(rawAudioUrl) || /\/api\/local-file\//i.test(rawAudioUrl)) {
      const resolved = await desktop.apiUrl(rawAudioUrl);
      audioBlob = await urlToBlob(resolved);
    }
  } else if (rawAudioUrl && !rawAudioUrl.startsWith('http://') && !rawAudioUrl.startsWith('https://')) {
    audioBlob = await urlToBlob(rawAudioUrl);
  } else if (rawAudioUrl && !isProxyStreamUrl(rawAudioUrl) && track.source !== 'ytm') {
    audioBlob = await urlToBlob(rawAudioUrl);
  }

  if (!audioBlob && track.source === 'ytm') {
    const dl = await fetchBackendAudio(track);
    audioBlob = dl.blob;
    fileExt = dl.fileExt;
    track.audioUrl = URL.createObjectURL(audioBlob);
    track.fileExt = fileExt;
    track.hasOfflineAudio = true;
  }

  const coverBlob = await coverUrlToBlob(track.coverUrl);

  const record = {
    id: track.id,
    source: audioBlob ? 'offline' : track.source || 'local',
    uri: track.uri || '',
    title: track.title || 'Unknown Track',
    artist: track.artist || 'Unknown Artist',
    album: track.album || '',
    fileExt,
    durationSec: track.durationSec || 0,
    liked: Boolean(track.liked),
    lyrics: Array.isArray(track.lyrics) ? track.lyrics : [],
    audioBlob,
    coverBlob,
    hasOfflineAudio: Boolean(audioBlob),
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

  return rows.map((row) => ({
    id: row.id,
    source: row.audioBlob ? 'offline' : row.source || 'offline',
    uri: row.uri || '',
    title: row.title,
    artist: row.artist,
    album: row.album || '',
    fileExt: row.fileExt || 'wav',
    durationSec: row.durationSec || 0,
    liked: Boolean(row.liked),
    lyrics: Array.isArray(row.lyrics) ? row.lyrics : [],
    coverUrl: row.coverBlob ? URL.createObjectURL(row.coverBlob) : '',
    audioUrl: row.audioBlob ? URL.createObjectURL(row.audioBlob) : '',
    hasOfflineAudio: Boolean(row.audioBlob),
    savedAt: row.savedAt || 0,
  }));
}

async function saveCustomPlaylists(playlists) {
  const clean = (playlists || [])
    .filter((p) => !p.system && !p.spotifyId && !p.id.startsWith('sp-'))
    .map((p) => ({
      id: p.id,
      name: p.name,
      trackIds: Array.isArray(p.trackIds) ? p.trackIds : [],
    }));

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
