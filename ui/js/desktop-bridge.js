(() => {
'use strict';

// Cross-platform desktop bridge between the Lora UI, Tauri v2 IPC, and the local Rust Axum backend.

const DEFAULT_BACKEND_BASE = 'http://127.0.0.1:48124';

let _backendBaseCache = null;
let _backendBasePromise = null;
let _toastHandler = null;
let _fallbackListenerSeq = 0;

function isTauri() {
  return Boolean(
    typeof window !== 'undefined' &&
      (window.__TAURI_INTERNALS__ || typeof window.__TAURI__?.core?.invoke === 'function')
  );
}

function getInvoker() {
  if (typeof window === 'undefined') return null;
  if (typeof window.__TAURI__?.core?.invoke === 'function') {
    return (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
  }
  if (typeof window.__TAURI_INTERNALS__?.invoke === 'function') {
    return (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
  }
  return null;
}

async function invoke(cmd, args = {}) {
  const fn = getInvoker();
  if (!fn) {
    throw new Error(`Tauri IPC unavailable for command: ${cmd}`);
  }
  return fn(cmd, args);
}

async function listen(eventName, cb) {
  if (typeof cb !== 'function' || !isTauri()) {
    return () => {};
  }

  // Standard global Tauri v2 event API (when withGlobalTauri is enabled)
  if (typeof window.__TAURI__?.event?.listen === 'function') {
    try {
      const unlisten = await window.__TAURI__.event.listen(eventName, cb);
      return typeof unlisten === 'function' ? unlisten : () => {};
    } catch {
      return () => {};
    }
  }

  // Tauri v2 internal event bridge (works without withGlobalTauri)
  const internals = window.__TAURI_INTERNALS__;
  if (typeof internals?.transformCallback === 'function' && typeof internals?.invoke === 'function') {
    try {
      const callbackId = internals.transformCallback((evt) => {
        try {
          cb(evt);
        } catch {
          // Keep event loop healthy if listener throws
        }
      });
      const eventId = await internals.invoke('plugin:event|listen', {
        event: eventName,
        target: { kind: 'Any' },
        handler: callbackId,
      });
      return async () => {
        try {
          await internals.invoke('plugin:event|unlisten', {
            event: eventName,
            eventId,
          });
        } catch {
          // Ignore unlisten errors during teardown
        }
      };
    } catch {
      return () => {};
    }
  }

  // Last-resort no-op for environments without Tauri event plugin
  _fallbackListenerSeq += 1;
  void _fallbackListenerSeq;
  return () => {};
}

function normalizeBase(url) {
  if (!url || typeof url !== 'string') return '';
  return url.trim().replace(/\/+$/, '');
}

function normalizePath(path) {
  const p = String(path || '').trim();
  if (!p) return '/';
  return p.startsWith('/') ? p : `/${p}`;
}

function isAbsoluteUrl(url) {
  return /^(?:https?:|blob:|data:|file:)/i.test(String(url || ''));
}

async function probeSameOriginStatus() {
  if (typeof window === 'undefined' || !window.location) return false;
  const proto = window.location.protocol;
  if (proto !== 'http:' && proto !== 'https:') return false;
  if (window.location.hostname === 'tauri.localhost') return false;

  const ctrl = typeof AbortController === 'function' ? new AbortController() : null;
  const timer = ctrl ? setTimeout(() => ctrl.abort(), 1500) : null;
  try {
    const res = await fetch('/api/status', {
      cache: 'no-store',
      signal: ctrl ? ctrl.signal : undefined,
    });
    if (!res.ok) return false;
    const ct = (res.headers.get('content-type') || '').toLowerCase();
    if (!ct.includes('json')) return false;
    const data = await res.json().catch(() => null);
    return Boolean(data && (data.ok === true || typeof data.v !== 'undefined' || data.backend));
  } catch {
    return false;
  } finally {
    if (timer) clearTimeout(timer);
  }
}

async function resolveBackendBase() {
  if (_backendBaseCache !== null) return _backendBaseCache;
  if (_backendBasePromise) return _backendBasePromise;

  _backendBasePromise = (async () => {
    // 1. Check same-origin server first (browser / --headless / served by Rust Axum directly)
    if (await probeSameOriginStatus()) {
      _backendBaseCache = '';
      return '';
    }

    // 2. Ask Tauri IPC for the dynamically bound loopback Axum port
    if (isTauri()) {
      try {
        const url = await invoke('get_backend_url');
        const clean = normalizeBase(url);
        if (clean) {
          _backendBaseCache = clean;
          return clean;
        }
      } catch {
        // Fall through to default port without permanently locking a stale failure
      }
    }

    // 3. Local loopback fallback (dev / external browser)
    if (!isTauri()) {
      _backendBaseCache = DEFAULT_BACKEND_BASE;
    }
    return DEFAULT_BACKEND_BASE;
  })();

  try {
    return await _backendBasePromise;
  } finally {
    _backendBasePromise = null;
  }
}

function clearBackendCache() {
  _backendBaseCache = null;
  _backendBasePromise = null;
}

async function apiUrl(path) {
  const raw = String(path || '').trim();
  if (!raw) return '';
  if (isAbsoluteUrl(raw)) {
    // Rewrite stale hardcoded :48124 backend URLs if backend runs on a dynamic port or same-origin
    if (/^http:\/\/127\.0\.0\.1:48124(\/|$)/i.test(raw)) {
      const base = await resolveBackendBase();
      if (base !== DEFAULT_BACKEND_BASE) {
        return raw.replace(/^http:\/\/127\.0\.0\.1:48124/i, base);
      }
    }
    return raw;
  }
  const base = await resolveBackendBase();
  return `${base}${normalizePath(raw)}`;
}

async function parseJsonOrThrow(res) {
  const data = await res.json().catch(() => ({}));
  if (!res.ok || data.ok === false) {
    const msg = data.error || data.message || `Request failed (${res.status})`;
    const err = new Error(msg);
    err.status = res.status;
    err.data = data;
    throw err;
  }
  return data;
}

async function apiRequest(path, options = {}) {
  const base = await resolveBackendBase();
  const isAbs = isAbsoluteUrl(path);
  const norm = isAbs ? path : normalizePath(path);
  const primaryUrl = isAbs ? await apiUrl(path) : `${base}${norm}`;

  let res;
  try {
    res = await fetch(primaryUrl, options);
  } catch (netErr) {
    if (!isAbs && base === '') {
      // Same-origin vanished or is static-only; retry loopback fallback once
      res = await fetch(`${DEFAULT_BACKEND_BASE}${norm}`, options);
    } else {
      throw netErr;
    }
  }

  // If same-origin served an HTML 404 from a static dev server, retry loopback backend once
  if (!isAbs && base === '' && res.status === 404) {
    const ct = (res.headers.get('content-type') || '').toLowerCase();
    if (!ct.includes('json')) {
      res = await fetch(`${DEFAULT_BACKEND_BASE}${norm}`, options);
    }
  }

  return parseJsonOrThrow(res);
}

async function apiGet(path) {
  return apiRequest(path, { method: 'GET' });
}

async function apiPost(path, body) {
  return apiRequest(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body === undefined ? {} : body),
  });
}

async function getSettings() {
  if (isTauri()) {
    return invoke('get_settings');
  }
  const data = await apiGet('/api/settings');
  return data && data.settings ? data.settings : data;
}

async function saveSettings(settings) {
  if (isTauri()) {
    return invoke('save_settings', { settings });
  }
  const data = await apiPost('/api/settings', settings);
  return data && data.settings ? data.settings : data;
}

async function getToolStatus() {
  if (isTauri()) {
    return invoke('get_tool_status');
  }
  return apiGet('/api/tools/status');
}

async function installYtdlp() {
  if (isTauri()) {
    return invoke('install_ytdlp');
  }
  const data = await apiPost('/api/tools/install-ytdlp', {});
  return data && data.ytdlp ? data.ytdlp : data;
}

async function pickMusicFolder() {
  if (!isTauri()) return null;
  return invoke('pick_music_folder');
}

async function pickAudioFiles() {
  if (!isTauri()) return [];
  return invoke('pick_audio_files');
}

async function pickDownloadDir() {
  if (!isTauri()) return null;
  return invoke('pick_download_dir');
}

async function exportTrackFile(trackKey, suggestedName) {
  if (!isTauri()) return null;
  return invoke('export_track_file', {
    trackKey: String(trackKey || ''),
    suggestedName: String(suggestedName || 'track.m4a'),
  });
}

async function openDownloadsDir() {
  if (!isTauri()) return false;
  await invoke('open_downloads_dir');
  return true;
}

async function openDataDir() {
  if (!isTauri()) return false;
  await invoke('open_data_dir');
  return true;
}

async function loadAppState() {
  if (isTauri()) {
    return invoke('load_app_state');
  }
  const data = await apiGet('/api/state');
  return data && data.state ? data.state : data;
}

async function saveAppState(payload) {
  if (isTauri()) {
    return invoke('save_app_state', { payload });
  }
  const data = await apiPost('/api/state', payload);
  return data && data.state ? data.state : data;
}

async function updateNowPlaying(meta = {}) {
  const title = String(meta.title || '');
  const artist = String(meta.artist || '');
  const album = String(meta.album || '');
  const coverUrl = String(meta.coverUrl || '');
  const playing = Boolean(meta.playing);
  const rawDuration = Number(meta.durationSec);
  const rawPosition = Number(meta.positionSec);
  const durationSec = Number.isFinite(rawDuration) && rawDuration > 0 ? rawDuration : null;
  const positionSec = Number.isFinite(rawPosition) && rawPosition >= 0 ? rawPosition : null;

  // Browser / WebView Media Session API
  if (typeof navigator !== 'undefined' && navigator.mediaSession) {
    try {
      if (typeof MediaMetadata === 'function' && (title || artist)) {
        navigator.mediaSession.metadata = new MediaMetadata({
          title,
          artist,
          album,
          artwork: coverUrl ? [{ src: coverUrl }] : [],
        });
      }
      navigator.mediaSession.playbackState = playing ? 'playing' : 'paused';
      if (
        typeof navigator.mediaSession.setPositionState === 'function' &&
        durationSec !== null &&
        positionSec !== null
      ) {
        navigator.mediaSession.setPositionState({
          duration: durationSec,
          position: Math.min(positionSec, durationSec),
          playbackRate: playing ? 1 : 0,
        });
      }
    } catch {
      // Some WebKit builds throw on unsupported artwork or position states
    }
  }

  // Native tray tooltip + OS MPRIS / SMTC via Tauri IPC
  if (isTauri()) {
    try {
      await invoke('update_now_playing', {
        title,
        artist,
        album,
        coverUrl,
        playing,
        durationSec,
        positionSec,
      });
    } catch {
      // Never interrupt playback if tray or media daemon is unavailable
    }
  }
}

function onMediaAction(handler) {
  if (typeof handler !== 'function') {
    return () => {};
  }

  const dispatch = (action) => {
    if (!action) return;
    handler(action);
  };

  let tauriUnlisten = () => {};
  if (isTauri()) {
    listen('lora://media-action', (evt) => {
      const payload = evt && typeof evt === 'object' && 'payload' in evt ? evt.payload : evt;
      dispatch(payload);
    }).then((fn) => {
      tauriUnlisten = fn;
    });
  }

  const registeredActions = [];
  if (typeof navigator !== 'undefined' && navigator.mediaSession?.setActionHandler) {
    const map = [
      ['play', 'play'],
      ['pause', 'pause'],
      ['previoustrack', 'prev'],
      ['nexttrack', 'next'],
      ['stop', 'stop'],
    ];
    for (const [mediaAction, normalized] of map) {
      try {
        navigator.mediaSession.setActionHandler(mediaAction, () => dispatch(normalized));
        registeredActions.push(mediaAction);
      } catch {
        // Unsupported action on this runtime
      }
    }
  }

  return () => {
    try {
      tauriUnlisten();
    } catch {
      // Ignore cleanup errors
    }
    if (typeof navigator !== 'undefined' && navigator.mediaSession?.setActionHandler) {
      for (const mediaAction of registeredActions) {
        try {
          navigator.mediaSession.setActionHandler(mediaAction, null);
        } catch {
          // Ignore cleanup errors
        }
      }
    }
  };
}

async function quitApp() {
  if (!isTauri()) return false;
  await invoke('quit_app');
  return true;
}

async function showMainWindow() {
  if (!isTauri()) return false;
  await invoke('show_main_window');
  return true;
}

function setToastHandler(fn) {
  _toastHandler = typeof fn === 'function' ? fn : null;
}

function toast(message, kind = 'info') {
  const msg = String(message || '');
  const level = String(kind || 'info');
  if (!msg) return;

  if (_toastHandler) {
    try {
      _toastHandler(msg, level);
      return;
    } catch {
      // Fall through to event/console fallback
    }
  }

  if (typeof window !== 'undefined' && typeof CustomEvent === 'function') {
    window.dispatchEvent(
      new CustomEvent('lora:toast', {
        detail: { message: msg, kind: level },
      })
    );
  }
  if (level === 'error') {
    console.error(`[Lora] ${msg}`);
  } else if (level === 'warn' || level === 'warning') {
    console.warn(`[Lora] ${msg}`);
  } else {
    console.info(`[Lora] ${msg}`);
  }
}

window.LoraDesktop = {
  isTauri,
  invoke,
  listen,
  resolveBackendBase,
  clearBackendCache,
  apiUrl,
  apiGet,
  apiPost,
  getSettings,
  saveSettings,
  getToolStatus,
  installYtdlp,
  pickMusicFolder,
  pickAudioFiles,
  pickDownloadDir,
  exportTrackFile,
  openDownloadsDir,
  openDataDir,
  loadAppState,
  saveAppState,
  updateNowPlaying,
  onMediaAction,
  quitApp,
  showMainWindow,
  setToastHandler,
  toast,
};
})();
