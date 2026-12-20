(() => {
'use strict';

// Spotify OAuth 2.0 PKCE + Web Playback SDK + Web API + LRCLIB synced lyrics.

const STORAGE_KEYS = {
  clientId: 'aura_spotify_client_id',
  verifier: 'aura_spotify_pkce_verifier',
  token: 'aura_spotify_token',
  refresh: 'aura_spotify_refresh',
  expiresAt: 'aura_spotify_expires_at',
};

const SCOPES = [
  'streaming',
  'user-read-email',
  'user-read-private',
  'user-library-read',
  'playlist-read-private',
  'playlist-read-collaborative',
  'user-read-playback-state',
  'user-modify-playback-state',
].join(' ');

function getRedirectUri() {
  return `${window.location.origin}${window.location.pathname}`;
}

function getSavedClientId() {
  return localStorage.getItem(STORAGE_KEYS.clientId) || '';
}

function saveClientId(id) {
  localStorage.setItem(STORAGE_KEYS.clientId, (id || '').trim());
}

function generateRandomString(length) {
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~';
  const bytes = new Uint8Array(length);
  crypto.getRandomValues(bytes);
  let out = '';
  for (let i = 0; i < bytes.length; i++) {
    out += chars[bytes[i] % chars.length];
  }
  return out;
}

async function sha256Base64Url(plain) {
  const encoded = new TextEncoder().encode(plain);
  const digest = await crypto.subtle.digest('SHA-256', encoded);
  const bytes = new Uint8Array(digest);
  let bin = '';
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

async function startAuth(clientId) {
  const trimmed = (clientId || '').trim();
  if (!trimmed) throw new Error('Enter your Spotify Client ID first');
  saveClientId(trimmed);

  const verifier = generateRandomString(64);
  localStorage.setItem(STORAGE_KEYS.verifier, verifier);
  const challenge = await sha256Base64Url(verifier);

  const params = new URLSearchParams({
    client_id: trimmed,
    response_type: 'code',
    redirect_uri: getRedirectUri(),
    scope: SCOPES,
    code_challenge_method: 'S256',
    code_challenge: challenge,
  });

  window.location.href = `https://accounts.spotify.com/authorize?${params.toString()}`;
}

async function exchangeCode(code) {
  const clientId = getSavedClientId();
  const verifier = localStorage.getItem(STORAGE_KEYS.verifier);
  if (!clientId || !verifier) {
    throw new Error('Missing PKCE verifier or Client ID');
  }

  const body = new URLSearchParams({
    client_id: clientId,
    grant_type: 'authorization_code',
    code,
    redirect_uri: getRedirectUri(),
    code_verifier: verifier,
  });

  const res = await fetch('https://accounts.spotify.com/api/token', {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: body.toString(),
  });
  const data = await res.json();
  if (!res.ok) {
    throw new Error(data.error_description || data.error || 'Spotify token exchange failed');
  }
  storeTokens(data);
  localStorage.removeItem(STORAGE_KEYS.verifier);
}

function storeTokens(data) {
  if (data.access_token) {
    localStorage.setItem(STORAGE_KEYS.token, data.access_token);
  }
  if (data.refresh_token) {
    localStorage.setItem(STORAGE_KEYS.refresh, data.refresh_token);
  }
  const ttl = Number(data.expires_in || 3600) * 1000;
  localStorage.setItem(STORAGE_KEYS.expiresAt, String(Date.now() + ttl - 60000));
}

async function refreshToken() {
  const refresh = localStorage.getItem(STORAGE_KEYS.refresh);
  const clientId = getSavedClientId();
  if (!refresh || !clientId) return null;

  const body = new URLSearchParams({
    client_id: clientId,
    grant_type: 'refresh_token',
    refresh_token: refresh,
  });

  const res = await fetch('https://accounts.spotify.com/api/token', {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: body.toString(),
  });
  if (!res.ok) {
    disconnect();
    return null;
  }
  const data = await res.json();
  storeTokens(data);
  return data.access_token;
}

async function getAccessToken() {
  const token = localStorage.getItem(STORAGE_KEYS.token);
  if (!token) return null;
  const expiresAt = Number(localStorage.getItem(STORAGE_KEYS.expiresAt) || 0);
  if (Date.now() >= expiresAt) {
    return await refreshToken();
  }
  return token;
}

function disconnect() {
  localStorage.removeItem(STORAGE_KEYS.token);
  localStorage.removeItem(STORAGE_KEYS.refresh);
  localStorage.removeItem(STORAGE_KEYS.expiresAt);
  localStorage.removeItem(STORAGE_KEYS.verifier);
}

async function handleRedirectIfPresent() {
  const url = new URL(window.location.href);
  const code = url.searchParams.get('code');
  const err = url.searchParams.get('error');
  if (!code && !err) return false;

  url.searchParams.delete('code');
  url.searchParams.delete('state');
  url.searchParams.delete('error');
  window.history.replaceState({}, '', url.toString());

  if (err) {
    throw new Error(`Spotify login canceled: ${err}`);
  }
  await exchangeCode(code);
  return true;
}

async function apiFetch(pathOrUrl, options = {}) {
  const token = await getAccessToken();
  if (!token) throw new Error('Not connected to Spotify');
  const url = pathOrUrl.startsWith('http') ? pathOrUrl : `https://api.spotify.com/v1${pathOrUrl}`;
  const res = await fetch(url, {
    ...options,
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
      ...(options.headers || {}),
    },
  });
  if (res.status === 204) return null;
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(data?.error?.message || `Spotify API error (${res.status})`);
  }
  return data;
}

function mapSpotifyTrack(item) {
  if (!item || item.is_local || !item.uri || !item.uri.startsWith('spotify:track:')) return null;
  const images = item.album?.images || [];
  const coverUrl = images[0]?.url || images[1]?.url || '';
  const artist = (item.artists || []).map((a) => a.name).join(', ') || 'Spotify Artist';
  return {
    id: `sp-${item.id || item.uri}`,
    source: 'spotify',
    uri: item.uri,
    title: item.name || 'Unknown Track',
    artist,
    album: item.album?.name || '',
    durationSec: (item.duration_ms || 0) / 1000,
    coverUrl,
    audioUrl: '',
    lyrics: [],
    liked: false,
  };
}

async function fetchAllPages(initialPath, maxPages = 20) {
  const items = [];
  let nextUrl = initialPath;
  let page = 0;
  while (nextUrl && page < maxPages) {
    const data = await apiFetch(nextUrl);
    if (Array.isArray(data?.items)) {
      items.push(...data.items);
    }
    nextUrl = data?.next || null;
    page++;
  }
  return items;
}

async function fetchProfile() {
  return apiFetch('/me');
}

async function fetchSavedTracks() {
  const items = await fetchAllPages('/me/tracks?limit=50', 10);
  return items.map((it) => mapSpotifyTrack(it.track)).filter(Boolean);
}

async function fetchPlaylists() {
  const items = await fetchAllPages('/me/playlists?limit=50', 20);
  return items
    .filter((pl) => pl && pl.id)
    .map((pl) => ({
      id: `sp-pl-${pl.id}`,
      spotifyId: pl.id,
      name: pl.name || 'Untitled Playlist',
      count: pl.items?.total ?? pl.tracks?.total ?? 0,
      coverUrl: pl.images?.[0]?.url || '',
    }));
}

async function fetchPlaylistTracks(spotifyPlaylistId) {
  const id = encodeURIComponent(spotifyPlaylistId);
  let items;
  try {
    items = await fetchAllPages(`/playlists/${id}/items?limit=100&additional_types=track`, 15);
  } catch {
    items = await fetchAllPages(`/playlists/${id}/tracks?limit=100&additional_types=track`, 15);
  }
  return items.map((it) => mapSpotifyTrack(it?.item || it?.track)).filter(Boolean);
}

async function searchTracks(query) {
  const q = (query || '').trim();
  if (!q) return [];
  // Spotify 2026 Web API caps /search limit at 10; fetch up to 2 pages (20 tracks)
  const page1 = await apiFetch(`/search?type=track&limit=10&offset=0&q=${encodeURIComponent(q)}`);
  const out = [...(page1?.tracks?.items || [])];
  if (page1?.tracks?.next) {
    const page2 = await apiFetch(page1.tracks.next).catch(() => null);
    if (page2?.tracks?.items) out.push(...page2.tracks.items);
  }
  return out.map(mapSpotifyTrack).filter(Boolean);
}

function loadSdkScript() {
  if (window.Spotify?.Player) return Promise.resolve();
  return new Promise((resolve, reject) => {
    const existing = document.getElementById('spotify-sdk-script');
    if (existing) {
      window.onSpotifyWebPlaybackSDKReady = resolve;
      return;
    }
    window.onSpotifyWebPlaybackSDKReady = resolve;
    const s = document.createElement('script');
    s.id = 'spotify-sdk-script';
    s.src = 'https://sdk.scdn.co/spotify-player.js';
    s.async = true;
    s.onerror = () => reject(new Error('Failed to load Spotify Web Playback SDK'));
    document.head.appendChild(s);
  });
}

async function createWebPlayer({ onReady, onStateChange, onError }) {
  await loadSdkScript();
  const player = new window.Spotify.Player({
    name: 'Aura Music Player',
    getOAuthToken: async (cb) => {
      const token = await getAccessToken();
      if (token) cb(token);
    },
    volume: 0.85,
  });

  player.addListener('ready', ({ device_id }) => onReady?.(device_id));
  player.addListener('not_ready', () => onError?.('Spotify player device went offline'));
  player.addListener('initialization_error', ({ message }) => onError?.(message));
  player.addListener('authentication_error', ({ message }) => onError?.(message));
  player.addListener('account_error', ({ message }) =>
    onError?.(`${message} (Spotify Premium required for browser playback)`)
  );
  player.addListener('player_state_changed', (state) => {
    if (state) onStateChange?.(state);
  });

  const ok = await player.connect();
  if (!ok) {
    throw new Error('Could not connect Spotify Web Playback SDK');
  }
  return player;
}

async function playUri(deviceId, uri, positionMs = 0) {
  if (!deviceId) throw new Error('Spotify player device not ready yet');
  return apiFetch(`/me/player/play?device_id=${encodeURIComponent(deviceId)}`, {
    method: 'PUT',
    body: JSON.stringify({ uris: [uri], position_ms: Math.max(0, Math.floor(positionMs)) }),
  });
}

async function fetchSyncedLyrics(title, artist, album, durationSec) {
  const { parseLrc } = window.Aura;
  const params = new URLSearchParams({
    track_name: title || '',
    artist_name: (artist || '').split(',')[0].trim(),
  });
  if (album) params.set('album_name', album);
  if (durationSec > 0) params.set('duration', String(Math.round(durationSec)));

  try {
    const res = await fetch(`https://lrclib.net/api/get?${params.toString()}`);
    if (!res.ok) return [];
    const data = await res.json();
    if (data.syncedLyrics) return parseLrc(data.syncedLyrics);
    if (data.plainLyrics) return parseLrc(data.plainLyrics);
  } catch {
    // Offline or not found
  }
  return [];
}

window.Aura = window.Aura || {};
window.Aura.Spotify = {
  getRedirectUri,
  getSavedClientId,
  saveClientId,
  startAuth,
  handleRedirectIfPresent,
  getAccessToken,
  disconnect,
  fetchProfile,
  fetchSavedTracks,
  fetchPlaylists,
  fetchPlaylistTracks,
  searchTracks,
  createWebPlayer,
  playUri,
  fetchSyncedLyrics,
};
})();
