(() => {
'use strict';

const {
  applyPalette,
  extractPaletteFromUrl,
  buildDemoTracks,
  generateProceduralCover,
  parseAudioMetadata,
  parseLrc,
  DiscVisualizer,
  OfflineStore,
  SimpMusic,
  StatsTracker,
} = window.Aura;

const PLAY_MODES = ['loop', 'single', 'shuffle'];
const MODE_LABELS = {
  loop: 'List Loop',
  single: 'Single Repeat',
  shuffle: 'Shuffle',
};

const Desktop = window.LoraDesktop || null;

const els = {
  coverImage: document.getElementById('coverImage'),
  discPlatter: document.getElementById('discPlatter'),
  discHalo: document.querySelector('.disc-halo'),
  visualizerCanvas: document.getElementById('visualizerCanvas'),
  trackTitle: document.getElementById('trackTitle'),
  trackArtist: document.getElementById('trackArtist'),
  btnLike: document.getElementById('btnLike'),
  btnLoadLrc: document.getElementById('btnLoadLrc'),
  progressTrack: document.getElementById('progressTrack'),
  progressFill: document.getElementById('progressFill'),
  progressThumb: document.getElementById('progressThumb'),
  timeCurrent: document.getElementById('timeCurrent'),
  timeTotal: document.getElementById('timeTotal'),
  btnMode: document.getElementById('btnMode'),
  btnPrev: document.getElementById('btnPrev'),
  btnPlay: document.getElementById('btnPlay'),
  btnNext: document.getElementById('btnNext'),
  btnQueue: document.getElementById('btnQueue'),
  iconPlay: document.getElementById('iconPlay'),
  iconPause: document.getElementById('iconPause'),
  lyricsViewport: document.getElementById('lyricsViewport'),
  lyricsList: document.getElementById('lyricsList'),
  btnTranslate: document.getElementById('btnTranslate'),
  btnMore: document.getElementById('btnMore'),
  btnMute: document.getElementById('btnMute'),
  volumeSlider: document.getElementById('volumeSlider'),
  queueDrawer: document.getElementById('queueDrawer'),
  queueList: document.getElementById('queueList'),
  queueCount: document.getElementById('queueCount'),
  btnCloseQueue: document.getElementById('btnCloseQueue'),
  optionsPopover: document.getElementById('optionsPopover'),
  btnOffsetMinus: document.getElementById('btnOffsetMinus'),
  btnOffsetPlus: document.getElementById('btnOffsetPlus'),
  offsetValue: document.getElementById('offsetValue'),
  spinSpeedSlider: document.getElementById('spinSpeedSlider'),
  vizGainSlider: document.getElementById('vizGainSlider'),
  btnAddFiles: document.getElementById('btnAddFiles'),
  btnAddFolder: document.getElementById('btnAddFolder'),
  fileInput: document.getElementById('fileInput'),
  folderInput: document.getElementById('folderInput'),
  lrcInput: document.getElementById('lrcInput'),
  dropOverlay: document.getElementById('dropOverlay'),
  tabNowPlaying: document.getElementById('tabNowPlaying'),
  tabDashboard: document.getElementById('tabDashboard'),
  tabLibrary: document.getElementById('tabLibrary'),
  tabStats: document.getElementById('tabStats'),
  viewNowPlaying: document.getElementById('viewNowPlaying'),
  viewDashboard: document.getElementById('viewDashboard'),
  viewLibrary: document.getElementById('viewLibrary'),
  viewStats: document.getElementById('viewStats'),
  dashboardSubtitle: document.getElementById('dashboardSubtitle'),
  btnRefreshDashboard: document.getElementById('btnRefreshDashboard'),
  dashFilterBar: document.getElementById('dashFilterBar'),
  dashQuickGrid: document.getElementById('dashQuickGrid'),
  dashHeroRow: document.getElementById('dashHeroRow'),
  dashFeaturedReleaseCard: document.getElementById('dashFeaturedReleaseCard'),
  dashFeaturedAvatar: document.getElementById('dashFeaturedAvatar'),
  dashFeaturedArtist: document.getElementById('dashFeaturedArtist'),
  dashFeaturedCover: document.getElementById('dashFeaturedCover'),
  dashFeaturedMeta: document.getElementById('dashFeaturedMeta'),
  dashFeaturedTitle: document.getElementById('dashFeaturedTitle'),
  btnFeaturedPlay: document.getElementById('btnFeaturedPlay'),
  btnFeaturedSave: document.getElementById('btnFeaturedSave'),
  dashMadeForHeading: document.getElementById('dashMadeForHeading'),
  btnShowAllMixes: document.getElementById('btnShowAllMixes'),
  dashDailyMixes: document.getElementById('dashDailyMixes'),
  dashSectionRecents: document.getElementById('dashSectionRecents'),
  btnShowAllRecents: document.getElementById('btnShowAllRecents'),
  dashRecents: document.getElementById('dashRecents'),
  dashSectionRelated: document.getElementById('dashSectionRelated'),
  dashRelHint: document.getElementById('dashRelHint'),
  btnShowAllRelated: document.getElementById('btnShowAllRelated'),
  dashRelated: document.getElementById('dashRelated'),
  dashSectionGenre: document.getElementById('dashSectionGenre'),
  dashGenreTitle: document.getElementById('dashGenreTitle'),
  dashGenreHint: document.getElementById('dashGenreHint'),
  btnShowAllGenre: document.getElementById('btnShowAllGenre'),
  dashGenrePicks: document.getElementById('dashGenrePicks'),
  dashSectionRecommended: document.getElementById('dashSectionRecommended'),
  dashRecHint: document.getElementById('dashRecHint'),
  btnShowAllRec: document.getElementById('btnShowAllRec'),
  dashRecommended: document.getElementById('dashRecommended'),
  dashSectionReleases: document.getElementById('dashSectionReleases'),
  dashNewReleases: document.getElementById('dashNewReleases'),
  btnStatsMonth: document.getElementById('btnStatsMonth'),
  btnStatsYear: document.getElementById('btnStatsYear'),
  btnStatsAll: document.getElementById('btnStatsAll'),
  statsPeriodSelect: document.getElementById('statsPeriodSelect'),
  btnResetStats: document.getElementById('btnResetStats'),
  statsSubtitle: document.getElementById('statsSubtitle'),
  statMinutesBig: document.getElementById('statMinutesBig'),
  statTotalTime: document.getElementById('statTotalTime'),
  statTotalPlays: document.getElementById('statTotalPlays'),
  statTopArtist: document.getElementById('statTopArtist'),
  statTopArtistImg: document.getElementById('statTopArtistImg'),
  statTopArtistMeta: document.getElementById('statTopArtistMeta'),
  statTopSong: document.getElementById('statTopSong'),
  statTopSongImg: document.getElementById('statTopSongImg'),
  statTopSongMeta: document.getElementById('statTopSongMeta'),
  statTopGenre: document.getElementById('statTopGenre'),
  statsInsightCover: document.getElementById('statsInsightCover'),
  statsInsightTitle: document.getElementById('statsInsightTitle'),
  statsInsightSub: document.getElementById('statsInsightSub'),
  topSongsChart: document.getElementById('topSongsChart'),
  topArtistsChart: document.getElementById('topArtistsChart'),
  playlistNav: document.getElementById('playlistNav'),
  songList: document.getElementById('songList'),
  libraryTitle: document.getElementById('libraryTitle'),
  libraryCount: document.getElementById('libraryCount'),
  btnNewPlaylist: document.getElementById('btnNewPlaylist'),
  btnImportSpotify: document.getElementById('btnImportSpotify'),
  spotifyImportModal: document.getElementById('spotifyImportModal'),
  btnCloseSpotifyModal: document.getElementById('btnCloseSpotifyModal'),
  spotifyUrlInput: document.getElementById('spotifyUrlInput'),
  btnDoSpotifyImport: document.getElementById('btnDoSpotifyImport'),
  spotifySpinner: document.getElementById('spotifySpinner'),
  spotifyImportBtnLabel: document.getElementById('spotifyImportBtnLabel'),
  spotifyImportStatus: document.getElementById('spotifyImportStatus'),
  btnDownloadPlaylist: document.getElementById('btnDownloadPlaylist'),
  btnExportAudio: document.getElementById('btnExportAudio'),
  btnShuffleAll: document.getElementById('btnShuffleAll'),
  btnPlayAll: document.getElementById('btnPlayAll'),
  btnOfflineTrack: document.getElementById('btnOfflineTrack'),
  networkBadge: document.getElementById('networkBadge'),
  ytmSearchWrap: document.getElementById('ytmSearchWrap'),
  ytmSearchInput: document.getElementById('ytmSearchInput'),
  btnYtmSearch: document.getElementById('btnYtmSearch'),
  speedSelect: document.getElementById('speedSelect'),
  sleepTimerSelect: document.getElementById('sleepTimerSelect'),
  chkSponsorBlock: document.getElementById('chkSponsorBlock'),
  chkYtmRadio: document.getElementById('chkYtmRadio'),
  btnOpenEq: document.getElementById('btnOpenEq'),
  eqModal: document.getElementById('eqModal'),
  btnCloseEqModal: document.getElementById('btnCloseEqModal'),
  eqPresetSelect: document.getElementById('eqPresetSelect'),
  eqBands: document.getElementById('eqBands'),
  btnResetEq: document.getElementById('btnResetEq'),
  btnSettings: document.getElementById('btnSettings'),
  settingsModal: document.getElementById('settingsModal'),
  btnCloseSettingsModal: document.getElementById('btnCloseSettingsModal'),
  btnRefreshTools: document.getElementById('btnRefreshTools'),
  settingsBackendUrl: document.getElementById('settingsBackendUrl'),
  statusBackendDot: document.getElementById('statusBackendDot'),
  statusBackendText: document.getElementById('statusBackendText'),
  statusYtdlpDot: document.getElementById('statusYtdlpDot'),
  statusYtdlpText: document.getElementById('statusYtdlpText'),
  statusFfmpegDot: document.getElementById('statusFfmpegDot'),
  statusFfmpegText: document.getElementById('statusFfmpegText'),
  btnInstallYtdlp: document.getElementById('btnInstallYtdlp'),
  ytdlpSpinner: document.getElementById('ytdlpSpinner'),
  ytdlpBtnLabel: document.getElementById('ytdlpBtnLabel'),
  ytdlpInstallStatus: document.getElementById('ytdlpInstallStatus'),
  settingsDownloadDir: document.getElementById('settingsDownloadDir'),
  btnChooseDownloadDir: document.getElementById('btnChooseDownloadDir'),
  btnOpenDownloads: document.getElementById('btnOpenDownloads'),
  btnOpenDataDir: document.getElementById('btnOpenDataDir'),
  chkCloseToTray: document.getElementById('chkCloseToTray'),
  chkAutoTranslate: document.getElementById('chkAutoTranslate'),
  selectAudioQuality: document.getElementById('selectAudioQuality'),
  selectYtdlpCookies: document.getElementById('selectYtdlpCookies'),
  btnSaveSettings: document.getElementById('btnSaveSettings'),
  settingsSaveStatus: document.getElementById('settingsSaveStatus'),
  btnSaveBackup: document.getElementById('btnSaveBackup'),
  btnRestoreBackup: document.getElementById('btnRestoreBackup'),
  backupStatus: document.getElementById('backupStatus'),
  toastContainer: document.getElementById('toastContainer'),
};

let initialTracks = [];
try {
  initialTracks = buildDemoTracks();
} catch (err) {
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = `Demo init warning: ${err?.message || err}`;
}

const state = {
  libraryTracks: [...initialTracks],
  tracks: [...initialTracks],
  offlineTracks: [],
  offlineIds: new Set(),
  playlists: [
    { id: 'all', name: 'All Songs', system: true },
    { id: 'offline', name: 'Downloaded (Offline)', system: true },
    { id: 'favorites', name: 'Favorites', system: true },
    { id: 'ytm-home', name: 'YT Music Charts', system: true },
    { id: 'ytm-search', name: 'YT Music Search', system: true },
    { id: 'chill', name: 'Night Drive', system: false, trackIds: [] },
  ],
  ytmHomeTracks: [],
  ytmSearchResults: [],
  sponsorSegments: [],
  lastSkippedSegmentKey: '',
  eqGains: SimpMusic.loadSavedEqGains(),
  eqFilters: [],
  sleepTimerId: null,
  statsMode: 'month',
  statsPeriodKey: StatsTracker.getDateKeys().month,
  statsRecordedTrackId: null,
  statsLastUiRefresh: 0,
  dashboardData: null,
  dashboardLoading: false,
  dashFilter: 'all',
  loadGen: 0,
  _lastPreloadedVid: '',
  accentHex: '#5cb8ff',
  activePlaylistId: 'all',
  activeTab: 'now-playing',
  currentIndex: 0,
  isPlaying: false,
  autoAdvanceOnError: false,
  consecutivePlayErrors: 0,
  modeIndex: 0,
  discAngle: 0,
  spinSpeed: 1.0,
  lyricOffset: 0,
  showTranslation: true,
  activeLyricIndex: -1,
  userScrollingLyrics: false,
  userScrollTimer: null,
  isDraggingProgress: false,
  lastFrameTime: performance.now(),
  muted: false,
  lastVolume: 0.85,
  isScratching: false,
  wasPlayingBeforeScratch: false,
  scratchLastAngle: 0,
  scratchLastTime: 0,
  scratchLastMove: 0,
  favoriteIds: new Set(),
  desktopSettings: null,
  pendingDownloadDir: null,
  backendBase: '',
};

const audio = new Audio();
audio.crossOrigin = 'anonymous';
audio.preload = 'auto';
audio.preload = 'metadata';
audio.volume = state.lastVolume;

let audioCtx = null;
let analyser = null;
let freqData = null;
let scratchFilter = null;
let scratchOsc = null;
let scratchOscGain = null;
let scratchMasterGain = null;

function ensureAudioGraph() {
  if (audioCtx) {
    if (audioCtx.state === 'suspended') {
      audioCtx.resume();
    }
    return;
  }
  const AudioContextCls = window.AudioContext || window.webkitAudioContext;
  if (!AudioContextCls) return;
  audioCtx = new AudioContextCls();
  const source = audioCtx.createMediaElementSource(audio);
  analyser = audioCtx.createAnalyser();
  analyser.fftSize = 512;
  analyser.minDecibels = -78;
  analyser.maxDecibels = -18;
  analyser.smoothingTimeConstant = 0.70;

  // 10-band Web Audio Equalizer chain: source -> eq[0..9] -> analyser -> destination
  state.eqFilters = SimpMusic.EQ_FREQS.map((freq, idx) => {
    const f = audioCtx.createBiquadFilter();
    f.type = idx === 0 ? 'lowshelf' : idx === SimpMusic.EQ_FREQS.length - 1 ? 'highshelf' : 'peaking';
    f.frequency.value = freq;
    f.Q.value = 1.2;
    f.gain.value = state.eqGains[idx] || 0;
    return f;
  });

  let node = source;
  state.eqFilters.forEach((f) => {
    node.connect(f);
    node = f;
  });
  node.connect(analyser);
  analyser.connect(audioCtx.destination);
  freqData = new Uint8Array(analyser.frequencyBinCount);

  // Vinyl scratch texture + pitch-chirp generator routed through analyser
  const noiseLen = audioCtx.sampleRate * 2;
  const noiseBuf = audioCtx.createBuffer(1, noiseLen, audioCtx.sampleRate);
  const ch = noiseBuf.getChannelData(0);
  let lastOut = 0;
  for (let i = 0; i < noiseLen; i++) {
    const white = Math.random() * 2 - 1;
    // Pink/vinyl-textured noise with occasional micro-crackle
    lastOut = (lastOut + 0.08 * white) / 1.08;
    const crackle = Math.random() < 0.0025 ? (Math.random() * 2 - 1) * 0.65 : 0;
    ch[i] = lastOut * 2.8 + crackle;
  }
  const noiseSrc = audioCtx.createBufferSource();
  noiseSrc.buffer = noiseBuf;
  noiseSrc.loop = true;

  scratchFilter = audioCtx.createBiquadFilter();
  scratchFilter.type = 'bandpass';
  scratchFilter.frequency.value = 900;
  scratchFilter.Q.value = 2.4;

  scratchOsc = audioCtx.createOscillator();
  scratchOsc.type = 'sawtooth';
  scratchOsc.frequency.value = 140;

  const oscFilter = audioCtx.createBiquadFilter();
  oscFilter.type = 'lowpass';
  oscFilter.frequency.value = 650;

  scratchOscGain = audioCtx.createGain();
  scratchOscGain.gain.value = 0.22;

  scratchMasterGain = audioCtx.createGain();
  scratchMasterGain.gain.value = 0;

  noiseSrc.connect(scratchFilter);
  scratchFilter.connect(scratchMasterGain);
  scratchOsc.connect(oscFilter);
  oscFilter.connect(scratchOscGain);
  scratchOscGain.connect(scratchMasterGain);
  scratchMasterGain.connect(analyser);

  noiseSrc.start();
  scratchOsc.start();
}

const visualizer = new DiscVisualizer(els.visualizerCanvas, els.discPlatter);
let rafId = null;
let tickTimerId = null;
let vizSettled = false;
let lastVizTime = 0;
let lastRenderedAngle = -1;
let lastHaloScale = -1;
let lastProgressPct = -1;
let lastTimeCurStr = '';
let lastTimeTotStr = '';

function scheduleTick(forceViz = false) {
  if (forceViz) {
    vizSettled = false;
    lastVizTime = 0;
    if (tickTimerId !== null) {
      clearTimeout(tickTimerId);
      tickTimerId = null;
    }
  }
  if (document.hidden) return;
  if (rafId !== null || tickTimerId !== null) return;
  state.lastFrameTime = performance.now();
  rafId = requestAnimationFrame(tick);
}

visualizer.setOnResize(() => scheduleTick(true));
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) scheduleTick(true);
});

function formatTime(sec) {
  if (!Number.isFinite(sec) || sec < 0) return '00:00';
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

function updatePlayButton() {
  els.iconPlay.classList.toggle('hidden', state.isPlaying);
  els.iconPause.classList.toggle('hidden', !state.isPlaying);
}

function showToast(message, kind = 'info') {
  const text = String(message || '').trim();
  if (!text) return;
  const container = els.toastContainer;
  if (!container) return;

  while (container.children.length >= 5) {
    container.removeChild(container.firstChild);
  }

  const toast = document.createElement('div');
  const normalizedKind = ['info', 'success', 'error', 'warning'].includes(kind) ? kind : 'info';
  toast.className = `toast ${normalizedKind}`;
  toast.setAttribute('role', normalizedKind === 'error' ? 'alert' : 'status');

  const msgSpan = document.createElement('span');
  msgSpan.className = 'toast-msg';
  msgSpan.textContent = text;
  toast.appendChild(msgSpan);

  let dismissed = false;
  const dismiss = () => {
    if (dismissed) return;
    dismissed = true;
    toast.classList.add('leaving');
    setTimeout(() => toast.remove(), 220);
  };
  toast.addEventListener('click', dismiss);

  container.appendChild(toast);
  setTimeout(dismiss, normalizedKind === 'error' ? 5000 : 3600);
}

function syncNowPlayingMeta() {
  if (!Desktop?.updateNowPlaying) return;
  const track = getCurrentTrack();
  if (!track) return;
  Desktop.updateNowPlaying({
    title: track.title || 'Lora Music Player',
    artist: track.artist || '',
    album: track.album || '',
    coverUrl: track.coverUrl || '',
    playing: Boolean(state.isPlaying),
    durationSec: getPlaybackDuration() || Number(track.durationSec) || 0,
    positionSec: getPlaybackTime() || 0,
  }).catch(() => {});
}

function setToggleMute() {
  state.muted = !state.muted;
  const v = state.muted ? 0 : state.lastVolume;
  audio.volume = v;
  els.volumeSlider.value = String(v);
}

function handleMediaAction(payload) {
  const action = typeof payload === 'string' ? payload : payload?.action;
  if (!action) return;
  switch (action) {
    case 'play_pause':
    case 'toggle':
      togglePlay();
      break;
    case 'play':
      togglePlay(true);
      break;
    case 'pause':
      togglePlay(false);
      break;
    case 'next':
      nextTrack(1);
      break;
    case 'prev':
    case 'previous':
      nextTrack(-1);
      break;
    case 'mute':
      setToggleMute();
      break;
    case 'stop':
      togglePlay(false);
      setPlaybackTime(0);
      updateProgressUI();
      syncLyrics(true);
      syncNowPlayingMeta();
      break;
    case 'seek':
      if (Number.isFinite(payload?.positionSec)) {
        setPlaybackTime(payload.positionSec);
        updateProgressUI();
        syncLyrics(true);
        syncNowPlayingMeta();
      }
      break;
    default:
      break;
  }
}

async function applyTrackPalette(coverUrl) {
  try {
    const palette = await extractPaletteFromUrl(coverUrl);
    applyPalette(palette);
    state.accentHex = palette.accent;
    visualizer.setAccent(palette.accentRgb);
    scheduleTick(true);
  } catch {
    // Keep existing palette if image sampling fails
  }
}

function renderLyrics(lyrics) {
  els.lyricsList.innerHTML = '';
  state.activeLyricIndex = -1;

  if (!lyrics || lyrics.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'lyrics-empty';
    empty.textContent = 'No synchronized lyrics loaded. Click the lyric icon or drop an .lrc file.';
    els.lyricsList.appendChild(empty);
    return;
  }

  const fragment = document.createDocumentFragment();
  lyrics.forEach((line, idx) => {
    const row = document.createElement('div');
    row.className = 'lyric-line';
    row.dataset.index = String(idx);

    const primary = document.createElement('div');
    primary.className = 'lyric-primary';
    primary.textContent = line.primary;
    row.appendChild(primary);

    if (line.secondary) {
      const secondary = document.createElement('div');
      secondary.className = 'lyric-secondary';
      secondary.textContent = line.secondary;
      row.appendChild(secondary);
    }

    row.addEventListener('click', () => {
      setPlaybackTime(Math.max(0, line.time - state.lyricOffset), true);
      state.userScrollingLyrics = false;
      syncLyrics(true);
      if (!state.isPlaying) {
        togglePlay(true);
      }
    });

    fragment.appendChild(row);
  });

  els.lyricsList.appendChild(fragment);
  syncLyrics(true);
}

function getCurrentTrack() {
  return state.tracks[state.currentIndex] || null;
}

function getPlaybackDuration() {
  return Number.isFinite(audio.duration) ? audio.duration : 0;
}

function getPlaybackTime() {
  return audio.currentTime || 0;
}

function setPlaybackTime(sec) {
  const dur = getPlaybackDuration();
  const clamped = dur > 0 ? Math.min(dur, Math.max(0, sec)) : Math.max(0, sec);
  audio.currentTime = clamped;
}

function syncLyrics(forceScroll = false) {
  const track = getCurrentTrack();
  const lyrics = track?.lyrics;
  if (!lyrics || lyrics.length === 0) return;

  const currentTime = getPlaybackTime() + state.lyricOffset;
  let active = -1;
  for (let i = 0; i < lyrics.length; i++) {
    if (currentTime >= lyrics[i].time) {
      active = i;
    } else {
      break;
    }
  }

  if (active === state.activeLyricIndex && !forceScroll) return;
  state.activeLyricIndex = active;

  const children = els.lyricsList.children;
  for (let i = 0; i < children.length; i++) {
    const el = children[i];
    el.classList.toggle('active', i === active);
    el.classList.toggle('near', active !== -1 && Math.abs(i - active) === 1);
  }

  if (active >= 0 && (!state.userScrollingLyrics || forceScroll)) {
    const targetEl = children[active];
    if (targetEl) {
      const viewport = els.lyricsViewport;
      // Keep active line slightly above vertical center (matches reference screenshot)
      const targetTop =
        targetEl.offsetTop - viewport.clientHeight * 0.38 + targetEl.clientHeight / 2;
      viewport.scrollTo({
        top: Math.max(0, targetTop),
        behavior: forceScroll ? 'auto' : 'smooth',
      });
    }
  }
}

function switchTab(tab) {
  state.activeTab = tab;
  const isNow = tab === 'now-playing';
  const isDash = tab === 'dashboard';
  const isLib = tab === 'library';
  const isStats = tab === 'stats';
  els.tabNowPlaying.classList.toggle('active', isNow);
  els.tabDashboard.classList.toggle('active', isDash);
  els.tabLibrary.classList.toggle('active', isLib);
  els.tabStats.classList.toggle('active', isStats);
  els.tabNowPlaying.setAttribute('aria-selected', String(isNow));
  els.tabDashboard.setAttribute('aria-selected', String(isDash));
  els.tabLibrary.setAttribute('aria-selected', String(isLib));
  els.tabStats.setAttribute('aria-selected', String(isStats));
  els.viewNowPlaying.classList.toggle('hidden', !isNow);
  els.viewDashboard.classList.toggle('hidden', !isDash);
  els.viewLibrary.classList.toggle('hidden', !isLib);
  els.viewStats.classList.toggle('hidden', !isStats);
  if (isNow) {
    requestAnimationFrame(() => {
      visualizer.resize();
      scheduleTick(true);
    });
  }
  if (isDash) renderDashboardView(false);
  if (isLib) renderLibrary();
  if (isStats) renderStatsView();
}

function renderDashboardQuickGrid(data) {
  if (!els.dashQuickGrid) return;
  els.dashQuickGrid.innerHTML = '';
  const tiles = [];

  if (state.offlineTracks.length > 0) {
    tiles.push({
      title: 'Downloaded (Offline)',
      coverUrl: state.offlineTracks[0]?.coverUrl || '',
      action: () => {
        playPlaylistList(state.offlineTracks, 0, false);
      },
    });
  }

  state.playlists
    .filter((p) => !p.system)
    .forEach((pl) => {
      const plTracks = getPlaylistTracks(pl.id);
      tiles.push({
        title: pl.name,
        coverUrl: plTracks[0]?.coverUrl || state.libraryTracks[0]?.coverUrl || '',
        action: () => {
          if (plTracks.length > 0) playPlaylistList(plTracks, 0, false);
          else {
            state.activePlaylistId = pl.id;
            switchTab('library');
          }
        },
      });
    });

  (data?.quickPicks || []).forEach((qp) => {
    if (tiles.length >= 8) return;
    tiles.push({
      title: qp.title,
      coverUrl: qp.coverUrl || qp.tracks?.[0]?.coverUrl || '',
      action: () => {
        if (qp.tracks?.length) playPlaylistList(qp.tracks, 0, false);
      },
    });
  });

  if (tiles.length < 8 && data?.recommended?.length) {
    data.recommended.forEach((t) => {
      if (tiles.length >= 8) return;
      tiles.push({
        title: t.title,
        coverUrl: t.coverUrl || '',
        action: () => playPlaylistList([t, ...(data.recommended || []).filter((x) => x.id !== t.id)], 0, false),
      });
    });
  }

  tiles.slice(0, 8).forEach((tile) => {
    const btn = document.createElement('button');
    btn.className = 'dash-quick-tile';
    btn.type = 'button';

    const img = document.createElement('img');
    img.className = 'dash-quick-thumb';
    img.loading = 'lazy';
    img.referrerPolicy = 'no-referrer';
    img.src = tile.coverUrl || state.libraryTracks[0]?.coverUrl || '';
    img.alt = tile.title;

    const label = document.createElement('span');
    label.className = 'dash-quick-title';
    label.textContent = tile.title;

    btn.append(img, label);
    btn.addEventListener('click', tile.action);
    els.dashQuickGrid.appendChild(btn);
  });
}

async function openAndPlayRelease(rel, queueOnly = false) {
  if (!rel?.browseId) return;
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = `Loading release "${rel.title}"...`;
  try {
    const albTracks = await SimpMusic.fetchYtmAlbum(rel.browseId);
    if (albTracks.length > 0) {
      if (queueOnly) {
        const existing = new Set(state.tracks.map((t) => t.id));
        const fresh = albTracks.filter((t) => !existing.has(t.id));
        state.tracks.push(...fresh);
        renderQueue();
        if (hint) hint.textContent = `Queued ${fresh.length} track(s) from "${rel.title}"`;
      } else {
        playPlaylistList(albTracks, 0, false);
      }
    } else if (hint) {
      hint.textContent = 'No playable tracks found in release';
    }
  } catch (err) {
    if (hint) hint.textContent = `Release load error: ${err.message}`;
  }
}

function renderDashboardHero(data) {
  const rel = data?.featuredRelease;
  if (els.dashFeaturedReleaseCard) {
    els.dashFeaturedReleaseCard.classList.toggle('hidden', !rel);
  }
  if (rel) {
    els.dashFeaturedArtist.textContent = rel.artist || 'YouTube Music';
    els.dashFeaturedAvatar.src = rel.artistAvatar || rel.coverUrl || '';
    els.dashFeaturedAvatar.referrerPolicy = 'no-referrer';
    els.dashFeaturedCover.src = rel.coverUrl || '';
    els.dashFeaturedCover.referrerPolicy = 'no-referrer';
    els.dashFeaturedMeta.textContent = [rel.type || 'Single', rel.artist].filter(Boolean).join(' · ');
    els.dashFeaturedTitle.textContent = rel.title || 'New Release';
    els.btnFeaturedPlay.onclick = (e) => {
      e.stopPropagation();
      openAndPlayRelease(rel, false);
    };
    els.btnFeaturedSave.onclick = (e) => {
      e.stopPropagation();
      openAndPlayRelease(rel, true);
    };
    els.dashFeaturedReleaseCard.onclick = () => openAndPlayRelease(rel, false);
  }

  if (!els.dashDailyMixes) return;
  els.dashDailyMixes.innerHTML = '';
  const mixes = data?.dailyMixes || [];
  mixes.forEach((mix) => {
    const card = document.createElement('div');
    card.className = 'dash-card';

    const coverWrap = document.createElement('div');
    coverWrap.className = 'dash-cover-wrap';
    const img = document.createElement('img');
    img.className = 'dash-cover';
    img.loading = 'lazy';
    img.referrerPolicy = 'no-referrer';
    img.src = mix.coverUrl || '';
    img.alt = mix.title;
    coverWrap.appendChild(img);

    const badgeOverlay = document.createElement('div');
    badgeOverlay.className = 'dash-mix-badge';
    const pill = document.createElement('span');
    pill.className = 'dash-mix-pill';
    pill.style.background = mix.badgeColor || '#4be3b5';
    pill.textContent = 'Daily Mix';
    const num = document.createElement('span');
    num.className = 'dash-mix-num';
    num.style.color = mix.badgeColor || '#4be3b5';
    num.textContent = mix.mixNumber || '01';
    badgeOverlay.append(pill, num);
    coverWrap.appendChild(badgeOverlay);

    const playBadge = document.createElement('div');
    playBadge.className = 'dash-play-badge';
    playBadge.innerHTML = `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.14v14l11-7-11-7z"/></svg>`;
    coverWrap.appendChild(playBadge);

    const meta = document.createElement('div');
    meta.className = 'dash-meta';
    const title = document.createElement('div');
    title.className = 'dash-title';
    title.textContent = mix.title;
    const sub = document.createElement('div');
    sub.className = 'dash-artist';
    sub.textContent = mix.subtitle || mix.genre || 'Curated mix';
    meta.append(title, sub);

    card.append(coverWrap, meta);
    card.addEventListener('click', () => {
      if (mix.tracks?.length) playPlaylistList(mix.tracks, 0, false);
    });
    els.dashDailyMixes.appendChild(card);
  });
}

function renderDashboardGrid(container, items, isRelease = false) {
  if (!container) return;
  container.innerHTML = '';
  if (!items || items.length === 0) {
    container.innerHTML = `<div class="stats-empty">${state.dashboardLoading ? 'Loading personalized recommendations...' : 'No items yet — search or play tracks, then click Refresh.'}</div>`;
    return;
  }

  items.forEach((item, idx) => {
    const card = document.createElement('div');
    card.className = 'dash-card';

    const coverWrap = document.createElement('div');
    coverWrap.className = 'dash-cover-wrap';
    const imgSrc = item.coverUrl || (item.videoId ? `https://i.ytimg.com/vi/${item.videoId}/hqdefault.jpg` : '');
    if (imgSrc) {
      const img = document.createElement('img');
      img.className = 'dash-cover';
      img.loading = 'lazy';
      img.referrerPolicy = 'no-referrer';
      img.src = imgSrc;
      img.alt = item.title;
      if (item.videoId) {
        img.onerror = () => {
          img.onerror = null;
          img.src = `https://i.ytimg.com/vi/${item.videoId}/hqdefault.jpg`;
        };
      }
      coverWrap.appendChild(img);
    }

    const playBadge = document.createElement('div');
    playBadge.className = 'dash-play-badge';
    playBadge.innerHTML = `<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.14v14l11-7-11-7z"/></svg>`;
    coverWrap.appendChild(playBadge);

    const meta = document.createElement('div');
    meta.className = 'dash-meta';
    const title = document.createElement('div');
    title.className = 'dash-title';
    title.textContent = item.title;
    const artist = document.createElement('div');
    artist.className = 'dash-artist';
    artist.textContent = item.artist || 'YouTube Music';
    meta.append(title, artist);

    if (isRelease) {
      const tag = document.createElement('span');
      tag.className = 'dash-tag';
      tag.textContent = [item.type, item.year].filter(Boolean).join(' · ') || 'New Release';
      meta.appendChild(tag);
    }

    card.append(coverWrap, meta);

    card.addEventListener('click', () => {
      if (isRelease && item.browseId) {
        openAndPlayRelease(item, false);
      } else {
        const playable = items
          .filter((t) => t.videoId || t.audioUrl)
          .map((t) => ({
            ...t,
            source: t.videoId ? 'ytm' : t.source,
          }));
        const playIdx = Math.max(0, playable.findIndex((p) => p.id === item.id));
        if (playable.length > 0) {
          playPlaylistList(playable, playIdx, false);
        } else if (item.title) {
          SimpMusic.searchYtmSongs(`${item.title} ${item.artist || ''}`.trim())
            .then((found) => {
              if (found.length > 0) playPlaylistList(found, 0, false);
            })
            .catch(() => {});
        }
      }
    });

    container.appendChild(card);
  });
}

function applyDashboardFilter(filter) {
  state.dashFilter = filter || 'all';
  if (els.dashFilterBar) {
    els.dashFilterBar.querySelectorAll('.dash-pill').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.filter === state.dashFilter);
    });
  }
  const f = state.dashFilter;
  if (els.dashQuickGrid) els.dashQuickGrid.classList.toggle('hidden', f !== 'all');
  if (els.dashHeroRow) els.dashHeroRow.classList.toggle('hidden', f === 'related' || f === 'genre');
  if (els.dashSectionRecents) els.dashSectionRecents.classList.toggle('hidden', f === 'related' || f === 'genre');
  if (els.dashSectionRelated) els.dashSectionRelated.classList.toggle('hidden', f === 'genre');
  if (els.dashSectionGenre) els.dashSectionGenre.classList.toggle('hidden', f === 'related');
  if (els.dashSectionRecommended) els.dashSectionRecommended.classList.toggle('hidden', f === 'related');
  if (els.dashSectionReleases) els.dashSectionReleases.classList.toggle('hidden', f === 'related' || f === 'genre');
}

function renderDashboardSections(data, seeds) {
  renderDashboardQuickGrid(data);
  renderDashboardHero(data);

  const recents = StatsTracker.getRecentTracks();
  const recentDisplay = recents.length > 0 ? recents : state.libraryTracks.slice(0, 6);
  renderDashboardGrid(els.dashRecents, recentDisplay, false);

  renderDashboardGrid(els.dashRelated, data?.related || [], false);

  const genreName = data?.topGenreName || seeds?.topGenres?.[0] || 'Your Top Genre';
  if (els.dashGenreTitle) els.dashGenreTitle.textContent = `More in ${genreName}`;
  if (els.dashGenreHint) els.dashGenreHint.textContent = `Matched from your ${genreName} listens & searches`;
  renderDashboardGrid(els.dashGenrePicks, data?.genrePicks || [], false);

  renderDashboardGrid(els.dashRecommended, data?.recommended || [], false);
  renderDashboardGrid(els.dashNewReleases, data?.newReleases || [], true);
  applyDashboardFilter(state.dashFilter);
}

async function renderDashboardView(forceRefresh = false) {
  const seeds = StatsTracker.getDashboardSeeds();

  if (seeds.topArtists.length > 0) {
    els.dashboardSubtitle.textContent = `Tuned from ${seeds.topArtists.slice(0, 2).join(', ')}${seeds.recentSearches[0] ? ' & search "' + seeds.recentSearches[0] + '"' : ''}`;
    if (els.dashRecHint) {
      els.dashRecHint.textContent = seeds.recentSearches[0]
        ? `From recent search "${seeds.recentSearches[0]}" & top artists`
        : `Based on ${seeds.topArtists[0]}`;
    }
  } else if (seeds.recentSearches.length > 0) {
    els.dashboardSubtitle.textContent = `Tuned from your searches: ${seeds.recentSearches.slice(0, 2).join(', ')}`;
  } else {
    els.dashboardSubtitle.textContent = 'Personalized from your searches, listens & genres';
  }

  if (seeds.topTracks[0] && els.dashRelHint) {
    els.dashRelHint.textContent = `Because you played "${seeds.topTracks[0].title}"`;
  }

  if (state.dashboardData && !forceRefresh) {
    renderDashboardSections(state.dashboardData, seeds);
    return;
  }

  if (navigator.onLine === false) {
    els.dashboardSubtitle.textContent = 'Offline mode — connect to load fresh recommendations';
    renderDashboardSections(
      {
        recommended: state.offlineTracks,
        related: state.libraryTracks.slice(0, 6),
        genrePicks: state.offlineTracks,
        dailyMixes: [],
        quickPicks: [],
        newReleases: [],
      },
      seeds
    );
    return;
  }

  state.dashboardLoading = true;
  renderDashboardSections(null, seeds);

  try {
    const data = await SimpMusic.fetchYtmDashboard(seeds);
    state.dashboardData = data;
    state.dashboardLoading = false;
    renderDashboardSections(data, seeds);
  } catch (err) {
    state.dashboardLoading = false;
    els.dashboardSubtitle.textContent = `Dashboard error: ${err.message}`;
    renderDashboardSections(null, seeds);
  }
}

function populateStatsPeriods() {
  if (!els.statsPeriodSelect) return;
  els.statsPeriodSelect.innerHTML = '';
  if (state.statsMode === 'all') {
    els.statsPeriodSelect.classList.add('hidden');
    return;
  }
  els.statsPeriodSelect.classList.remove('hidden');
  const keys =
    state.statsMode === 'month' ? StatsTracker.getAvailableMonths() : StatsTracker.getAvailableYears();
  if (!keys.includes(state.statsPeriodKey)) {
    state.statsPeriodKey = keys[0];
  }
  keys.forEach((k) => {
    const opt = document.createElement('option');
    opt.value = k;
    opt.textContent = k;
    if (k === state.statsPeriodKey) opt.selected = true;
    els.statsPeriodSelect.appendChild(opt);
  });
}

function resolveLiveCover(item, isTrack) {
  if (item.coverUrl) return item.coverUrl;
  const pool = [
    ...state.tracks,
    ...state.libraryTracks,
    ...state.offlineTracks,
    ...state.ytmHomeTracks,
    ...state.ytmSearchResults,
  ];
  if (isTrack) {
    const match = pool.find((t) => t.id === item.id || t.title === item.title);
    return match?.coverUrl || '';
  }
  const match = pool.find(
    (t) => ((t.artist || '').split(',')[0].trim() === item.name) && t.coverUrl
  );
  return match?.coverUrl || '';
}

function renderRankedBars(container, items, isTrack) {
  if (!container) return;
  container.innerHTML = '';
  if (!items || items.length === 0) {
    container.innerHTML = `<div class="stats-empty">Play music to populate ${isTrack ? 'songs' : 'artists'}</div>`;
    return;
  }
  const maxSec = Math.max(1, items[0].seconds);
  items.forEach((item, idx) => {
    const row = document.createElement('div');
    row.className = 'ranked-row';

    const head = document.createElement('div');
    head.className = 'ranked-row-head';

    const left = document.createElement('div');
    left.className = 'ranked-left';
    const coverSrc = resolveLiveCover(item, isTrack);
    if (coverSrc) {
      const img = document.createElement('img');
      img.className = isTrack ? 'ranked-thumb' : 'ranked-thumb ranked-avatar';
      img.loading = 'lazy';
      img.referrerPolicy = 'no-referrer';
      img.src = coverSrc;
      img.alt = isTrack ? item.title : item.name;
      left.appendChild(img);
    }
    const title = document.createElement('span');
    title.className = 'ranked-title';
    title.textContent = isTrack
      ? `${idx + 1}. ${item.title} — ${item.artist}`
      : `${idx + 1}. ${item.name}`;
    left.appendChild(title);

    const metric = document.createElement('span');
    metric.className = 'ranked-metric';
    metric.textContent = isTrack
      ? `${StatsTracker.formatDurationHuman(item.seconds)} · ${item.plays || 0} plays`
      : StatsTracker.formatDurationHuman(item.seconds);

    head.append(left, metric);

    const barBg = document.createElement('div');
    barBg.className = 'ranked-bar-bg';
    const barFill = document.createElement('div');
    barFill.className = 'ranked-bar-fill';
    barFill.style.width = `${Math.max(4, Math.round((item.seconds / maxSec) * 100))}%`;
    barBg.appendChild(barFill);

    row.append(head, barBg);
    container.appendChild(row);
  });
}

function renderStatsView() {
  populateStatsPeriods();
  const summary = StatsTracker.getSummary(state.statsMode, state.statsPeriodKey);
  const totalMins = Math.round((summary.seconds || 0) / 60);
  if (els.statMinutesBig) els.statMinutesBig.textContent = String(totalMins);
  els.statTotalTime.textContent = StatsTracker.formatDurationHuman(summary.seconds);
  els.statTotalPlays.textContent = String(summary.plays);
  els.statTopGenre.textContent = summary.topGenres[0]?.name || '—';

  if (els.statsSubtitle) {
    els.statsSubtitle.textContent =
      state.statsMode === 'month'
        ? `This month · ${state.statsPeriodKey}`
        : state.statsMode === 'year'
        ? `This year · ${state.statsPeriodKey}`
        : 'All-time listening summary';
  }

  const topArtist = summary.topArtists[0];
  const topSong = summary.topTracks[0];

  els.statTopArtist.textContent = topArtist?.name || '—';
  if (els.statTopArtistMeta) {
    els.statTopArtistMeta.textContent = topArtist
      ? `${StatsTracker.formatDurationHuman(topArtist.seconds)} listened`
      : 'Play music to discover your top artist';
  }
  const fallbackArtistCover = topArtist ? resolveLiveCover(topArtist, false) : '';
  if (els.statTopArtistImg) {
    els.statTopArtistImg.referrerPolicy = 'no-referrer';
    els.statTopArtistImg.src = fallbackArtistCover;
    if (topArtist?.name && navigator.onLine !== false) {
      const requestedName = topArtist.name;
      SimpMusic.fetchYtmArtistCover(requestedName).then((artistPhoto) => {
        if (artistPhoto && els.statTopArtist.textContent === requestedName) {
          els.statTopArtistImg.src = artistPhoto;
        }
      }).catch(() => {});
    }
  }

  if (els.statTopSong) els.statTopSong.textContent = topSong?.title || '—';
  const topSongCover = topSong ? resolveLiveCover(topSong, true) : '';
  if (els.statTopSongImg) {
    els.statTopSongImg.referrerPolicy = 'no-referrer';
    els.statTopSongImg.src = topSongCover;
  }
  if (els.statTopSongMeta) {
    els.statTopSongMeta.textContent = topSong
      ? `${topSong.artist} · ${StatsTracker.formatDurationHuman(topSong.seconds)} · ${topSong.plays || 0} plays`
      : 'Play music to discover your top song';
  }

  const streak = StatsTracker.getListeningStreak();
  if (els.statsInsightTitle) {
    els.statsInsightTitle.textContent = streak > 0 ? `${streak}-day streak` : 'Start your streak';
  }
  if (els.statsInsightSub) {
    els.statsInsightSub.textContent = topSong
      ? `Top vibe: ${summary.topGenres[0]?.name || 'Music'} · Leading track ${topSong.title}`
      : 'Listen daily to grow your streak';
  }
  if (els.statsInsightCover) {
    els.statsInsightCover.referrerPolicy = 'no-referrer';
    els.statsInsightCover.src = topSongCover || fallbackArtistCover || '';
  }

  renderRankedBars(els.topSongsChart, summary.topTracks, true);
  renderRankedBars(els.topArtistsChart, summary.topArtists, false);
}

function getPlaylistTracks(playlistId) {
  if (playlistId === 'all') return state.libraryTracks;
  if (playlistId === 'offline') return state.offlineTracks;
  if (playlistId === 'favorites') {
    const likedMap = new Map();
    [...state.libraryTracks, ...state.tracks].forEach((t) => {
      if (t.liked) likedMap.set(t.id, t);
    });
    return [...likedMap.values()];
  }
  if (playlistId === 'ytm-home') return state.ytmHomeTracks;
  if (playlistId === 'ytm-search') return state.ytmSearchResults;
  const pl = state.playlists.find((p) => p.id === playlistId);
  if (!pl) return state.libraryTracks;
  const idSet = new Set(pl.trackIds || []);
  return state.libraryTracks.filter((t) => idSet.has(t.id));
}

async function selectPlaylist(pl) {
  state.activePlaylistId = pl.id;
  const hint = document.getElementById('dropHint');
  if (pl.id === 'ytm-home' && state.ytmHomeTracks.length === 0) {
    if (hint) hint.textContent = 'Loading YouTube Music charts...';
    try {
      state.ytmHomeTracks = await SimpMusic.fetchYtmHome();
      if (hint) hint.textContent = `Loaded ${state.ytmHomeTracks.length} YouTube Music tracks`;
    } catch (err) {
      if (hint) hint.textContent = `YT Music error: ${err.message}`;
    }
  }
  renderLibrary();
}

function renderLibrary() {
  if (!els.playlistNav || !els.songList) return;
  els.playlistNav.innerHTML = '';

  state.playlists.forEach((pl) => {
    const loadedTracks = getPlaylistTracks(pl.id);
    const li = document.createElement('li');
    li.className = 'playlist-nav-item' + (pl.id === state.activePlaylistId ? ' active' : '');

    const nameSpan = document.createElement('span');
    nameSpan.textContent = pl.name;
    const countSpan = document.createElement('span');
    countSpan.className = 'playlist-nav-count';
    countSpan.textContent = String(loadedTracks.length);

    li.append(nameSpan, countSpan);
    li.addEventListener('click', () => selectPlaylist(pl));
    els.playlistNav.appendChild(li);
  });

  const activePl = state.playlists.find((p) => p.id === state.activePlaylistId) || state.playlists[0];
  const visibleTracks = getPlaylistTracks(activePl.id);
  els.libraryTitle.textContent = activePl.name;
  els.libraryCount.textContent = `${visibleTracks.length} track${visibleTracks.length === 1 ? '' : 's'}`;

  els.songList.innerHTML = '';
  const customPlaylists = state.playlists.filter((p) => !p.system);

  if (visibleTracks.length === 0) {
    const empty = document.createElement('li');
    empty.className = 'lyrics-empty';
    empty.textContent = 'No songs in this playlist yet. Add tracks or assign songs from All Songs.';
    els.songList.appendChild(empty);
    return;
  }

  visibleTracks.forEach((track, idx) => {
    const globalIdx = state.tracks.indexOf(track);
    const li = document.createElement('li');
    li.className = 'song-row' + (globalIdx === state.currentIndex ? ' active' : '');

    const idxEl = document.createElement('span');
    idxEl.className = 'song-idx';
    idxEl.textContent = globalIdx === state.currentIndex && state.isPlaying ? '▶' : String(idx + 1);

    const img = document.createElement('img');
    img.className = 'song-thumb';
    img.loading = 'lazy';
    img.src = track.coverUrl;
    img.alt = track.title;

    const info = document.createElement('div');
    info.className = 'song-info';
    const title = document.createElement('div');
    title.className = 'song-title';
    title.textContent = track.title;
    const sub = document.createElement('div');
    sub.className = 'song-sub';
    sub.textContent = `${track.artist}${track.album ? ' · ' + track.album : ''}`;
    info.append(title, sub);

    const actions = document.createElement('div');
    actions.className = 'song-actions';

    if (customPlaylists.length > 0) {
      const sel = document.createElement('select');
      sel.className = 'song-playlist-select';
      sel.title = 'Add to playlist';
      const placeholder = document.createElement('option');
      placeholder.value = '';
      placeholder.textContent = '+ Playlist';
      sel.appendChild(placeholder);

      customPlaylists.forEach((cp) => {
        const opt = document.createElement('option');
        opt.value = cp.id;
        const exists = (cp.trackIds || []).includes(track.id);
        opt.textContent = exists ? `✓ ${cp.name}` : cp.name;
        sel.appendChild(opt);
      });

      sel.addEventListener('click', (e) => e.stopPropagation());
      sel.addEventListener('change', (e) => {
        e.stopPropagation();
        const targetPl = state.playlists.find((p) => p.id === sel.value);
        if (targetPl) {
          targetPl.trackIds = targetPl.trackIds || [];
          if (targetPl.trackIds.includes(track.id)) {
            targetPl.trackIds = targetPl.trackIds.filter((id) => id !== track.id);
          } else {
            targetPl.trackIds.push(track.id);
          }
          OfflineStore.saveCustomPlaylists(state.playlists, state.libraryTracks).catch(() => {});
          scheduleAutoBackup();
          renderLibrary();
        }
        sel.value = '';
      });
      actions.appendChild(sel);
    }

    const dlBtn = document.createElement('button');
    const isSaved = state.offlineIds.has(track.id);
    dlBtn.className = 'icon-btn' + (isSaved ? ' saved-offline' : '');
    dlBtn.title = isSaved ? 'Saved offline (click to remove)' : 'Download / Save offline';
    dlBtn.innerHTML = isSaved
      ? `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="20 6 9 17 4 12"/></svg>`
      : `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>`;
    dlBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      toggleTrackOffline(track);
    });
    actions.appendChild(dlBtn);

    const likeBtn = document.createElement('button');
    likeBtn.className = 'icon-btn like-btn' + (track.liked ? ' liked' : '');
    likeBtn.title = 'Favorite';
    likeBtn.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"/></svg>`;
    likeBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      track.liked = !track.liked;
      if (track.liked) state.favoriteIds.add(track.id);
      else state.favoriteIds.delete(track.id);
      if (globalIdx === state.currentIndex) {
        els.btnLike.classList.toggle('liked', track.liked);
        els.btnLike.setAttribute('aria-pressed', String(track.liked));
      }
      scheduleAutoBackup();
      renderLibrary();
    });
    actions.appendChild(likeBtn);

    li.append(idxEl, img, info, actions);
    if (track.source === 'ytm' && track.videoId && !track.audioUrl) {
      let hoverTimer = null;
      li.addEventListener('pointerenter', () => {
        if (hoverTimer || state._lastPreloadedVid === track.videoId) return;
        hoverTimer = setTimeout(() => {
          hoverTimer = null;
          if (navigator.onLine !== false && state._lastPreloadedVid !== track.videoId) {
            state._lastPreloadedVid = track.videoId;
            SimpMusic.preloadYtmStream(track.videoId);
          }
        }, 200);
      });
      li.addEventListener('pointerleave', () => {
        if (hoverTimer) {
          clearTimeout(hoverTimer);
          hoverTimer = null;
        }
      });
    }
    li.addEventListener('click', () => {
      playPlaylistList(visibleTracks, idx, false);
    });
    els.songList.appendChild(li);
  });
}

function renderQueue() {
  els.queueList.innerHTML = '';
  els.queueCount.textContent = `${state.tracks.length} track${state.tracks.length === 1 ? '' : 's'}`;

  state.tracks.forEach((track, idx) => {
    const li = document.createElement('li');
    li.className = 'queue-item' + (idx === state.currentIndex ? ' active' : '');

    const img = document.createElement('img');
    img.className = 'queue-thumb';
    img.src = track.coverUrl;
    img.alt = track.title;

    const meta = document.createElement('div');
    meta.className = 'queue-meta';
    const t = document.createElement('div');
    t.className = 'queue-title';
    t.textContent = track.title;
    const a = document.createElement('div');
    a.className = 'queue-artist';
    a.textContent = track.artist;
    meta.append(t, a);

    li.append(img, meta);

    if (idx === state.currentIndex) {
      const badge = document.createElement('span');
      badge.className = 'queue-badge';
      badge.textContent = state.isPlaying ? 'Playing' : 'Selected';
      li.appendChild(badge);
    }

    li.addEventListener('click', () => {
      loadTrack(idx, true);
    });
    els.queueList.appendChild(li);
  });
}

function isTrackPlayable(track) {
  return Boolean(track && (track.audioUrl || track.videoId || typeof track.buildAudio === 'function'));
}

function scheduleErrorSkip(expectedGen) {
  if (!state.autoAdvanceOnError || state.tracks.length <= 1 || state.consecutivePlayErrors >= 3) {
    return false;
  }
  state.consecutivePlayErrors += 1;
  setTimeout(() => {
    if (genMatches(expectedGen) && state.autoAdvanceOnError) {
      nextTrack(1);
    }
  }, 250);
  return true;
}

function genMatches(expectedGen) {
  return expectedGen === state.loadGen;
}

async function loadTrack(index, autoPlay = false) {
  if (index < 0 || index >= state.tracks.length) return;
  if (autoPlay) ensureAudioGraph();
  const gen = ++state.loadGen;
  state.autoAdvanceOnError = Boolean(autoPlay);
  state.currentIndex = index;
  const track = state.tracks[index];
  state.sponsorSegments = [];
  state.lastSkippedSegmentKey = '';
  state.lastAudioRecoveryKey = '';
  state.statsRecordedTrackId = null;

  // Update metadata immediately for snappy perceived load while stream URL resolves
  els.trackTitle.textContent = track.title;
  els.trackArtist.textContent = track.artist;
  els.coverImage.src = track.coverUrl;
  els.btnLike.classList.toggle('liked', Boolean(track.liked));
  els.btnLike.setAttribute('aria-pressed', String(Boolean(track.liked)));
  updateOfflineButton(track);
  els.progressFill.style.width = '0%';
  els.progressThumb.style.left = '0%';
  els.timeCurrent.textContent = '00:00';
  els.timeTotal.textContent = formatTime(track.durationSec || 0);
  renderLyrics(track.lyrics);
  renderQueue();
  applyTrackPalette(track.coverUrl);

  if (track.source === 'ytm' && !track.audioUrl && track.videoId) {
    const hint = document.getElementById('dropHint');
    if (hint) hint.textContent = `Resolving fast stream for "${track.title}"...`;
    try {
      const res = await SimpMusic.resolveYtmStream(track.videoId);
      if (gen !== state.loadGen) return;
      track.audioUrl = res.audioUrl;
      track.fileExt = res.fileExt || 'm4a';
      if (hint) hint.textContent = `Playing "${track.title}"`;
    } catch (err) {
      if (gen !== state.loadGen) return;
      const errMsg = `YT Music stream error: ${err.message}`;
      if (hint) hint.textContent = errMsg;
      if (autoPlay && scheduleErrorSkip(gen)) {
        showToast(`${errMsg} — skipping to next track`, 'error');
        return;
      }
      showToast(errMsg, 'error');
    }
  }
  if (gen !== state.loadGen) return;

  if (!track.audioUrl && typeof track.buildAudio === 'function' && autoPlay) {
    track.audioUrl = track.buildAudio();
  }
  if (track.audioUrl) {
    if (audio.getAttribute('src') !== track.audioUrl) {
      audio.src = track.audioUrl;
    }
    audio.playbackRate = parseFloat(els.speedSelect?.value || '1') || 1;
  } else {
    audio.removeAttribute('src');
  }
  renderLibrary();

  // Background prefetch next 2 upcoming YTM tracks sequentially so skipping/auto-advance plays instantly
  preloadUpcomingTracks(index, track.id);

  if (track.videoId && navigator.onLine !== false) {
    SimpMusic.fetchSponsorBlockSegments(track.videoId).then((segs) => {
      if (gen === state.loadGen && getCurrentTrack()?.id === track.id) {
        state.sponsorSegments = segs;
      }
    });
  }

  if (
    track.source === 'ytm' &&
    track.videoId &&
    els.chkYtmRadio?.checked &&
    index === state.tracks.length - 1 &&
    navigator.onLine !== false
  ) {
    SimpMusic.fetchYtmRadio(track.videoId).then((radioTracks) => {
      if (radioTracks.length > 0 && getCurrentTrack()?.id === track.id) {
        const existing = new Set(state.tracks.map((t) => t.id));
        const fresh = radioTracks.filter((rt) => !existing.has(rt.id));
        if (fresh.length > 0) {
          state.tracks.push(...fresh);
          renderQueue();
        }
      }
    }).catch(() => {});
  }

  if (track.source === 'ytm' && navigator.onLine !== false && (!track.lyrics || track.lyrics.length === 0)) {
    SimpMusic.fetchMultiSourceLyrics(track.title, track.artist, track.album, track.durationSec).then(async (fetched) => {
      if (fetched.length > 0 && gen === state.loadGen && getCurrentTrack()?.id === track.id) {
        if (state.showTranslation) {
          await SimpMusic.translateLyricsIfNeeded(fetched);
        }
        track.lyrics = fetched;
        renderLyrics(fetched);
      }
    });
  }

  if (autoPlay) {
    await togglePlay(true);
  } else {
    state.isPlaying = false;
    updatePlayButton();
    syncNowPlayingMeta();
  }
}

async function togglePlay(forcePlay = null) {
  const track = getCurrentTrack();
  if (!track) return;
  const shouldPlay = forcePlay !== null ? forcePlay : !state.isPlaying;

  if (shouldPlay) {
    if (!track.audioUrl && typeof track.buildAudio === 'function') {
      track.audioUrl = track.buildAudio();
      audio.src = track.audioUrl;
      audio.playbackRate = parseFloat(els.speedSelect?.value || '1') || 1;
      audio.load();
    }
    if (!track.audioUrl) {
      state.isPlaying = false;
      updatePlayButton();
      syncNowPlayingMeta();
      const hint = document.getElementById('dropHint');
      if (hint) hint.textContent = 'No audio stream available offline — connect to stream or download first.';
      if (state.autoAdvanceOnError && state.tracks.length > 1) {
        scheduleErrorSkip(state.loadGen);
      }
      return;
    }
    ensureAudioGraph();
    try {
      await audio.play();
      state.isPlaying = true;
      if (state.statsRecordedTrackId !== track.id) {
        StatsTracker.recordPlayStart(track);
        state.statsRecordedTrackId = track.id;
        scheduleAutoBackup();
      }
    } catch {
      state.isPlaying = false;
    }
  } else {
    audio.pause();
    state.isPlaying = false;
    state.autoAdvanceOnError = false;
    StatsTracker.flush();
  }
  updatePlayButton();
  renderQueue();
  syncNowPlayingMeta();
  scheduleTick(true);
}

async function preloadUpcomingTracks(fromIndex, currentTrackId) {
  if (navigator.onLine === false || state.tracks.length <= 1) return;
  const targets = [];
  for (let offset = 1; offset <= 2 && offset < state.tracks.length; offset += 1) {
    const candidate = state.tracks[(fromIndex + offset) % state.tracks.length];
    if (
      candidate &&
      candidate.id !== currentTrackId &&
      candidate.source === 'ytm' &&
      !candidate.audioUrl &&
      candidate.videoId &&
      !targets.includes(candidate.videoId)
    ) {
      targets.push(candidate.videoId);
    }
  }
  for (const vid of targets) {
    if (state._lastPreloadedVid === vid) continue;
    state._lastPreloadedVid = vid;
    await SimpMusic.preloadYtmStream(vid);
  }
}

function nextTrack(step = 1) {
  const count = state.tracks.length;
  if (count === 0) return;

  const mode = PLAY_MODES[state.modeIndex];
  const hasPlayable = state.tracks.some(isTrackPlayable);
  let nextIdx = state.currentIndex;

  // In shuffle mode, state.tracks is already Fisher-Yates shuffled: walk sequentially so
  // upcoming preloads hit 100% of the time with zero repeats until wrapping around.
  if (mode === 'shuffle' && step > 0 && state.currentIndex + step >= count && count > 1) {
    const currentId = getCurrentTrack()?.id;
    state.tracks = shuffleArray(state.tracks);
    if (state.tracks.length > 1 && state.tracks[0]?.id === currentId) {
      [state.tracks[0], state.tracks[1]] = [state.tracks[1], state.tracks[0]];
    }
    nextIdx = 0;
  } else {
    for (let offset = 1; offset <= count; offset += 1) {
      const candidate = (state.currentIndex + step * offset + count * offset) % count;
      if (!hasPlayable || isTrackPlayable(state.tracks[candidate])) {
        nextIdx = candidate;
        break;
      }
    }
  }
  loadTrack(nextIdx, true);
}

function updateProgressUI() {
  if (state.isDraggingProgress) return;
  const dur = getPlaybackDuration();
  const cur = getPlaybackTime();
  const pct = dur > 0 ? Math.min(100, (cur / dur) * 100) : 0;
  const roundedPct = Math.round(pct * 10) / 10;

  if (roundedPct !== lastProgressPct) {
    lastProgressPct = roundedPct;
    els.progressFill.style.width = `${roundedPct}%`;
    els.progressThumb.style.left = `${roundedPct}%`;
    const intPct = Math.round(roundedPct);
    if (els.progressTrack.getAttribute('aria-valuenow') !== String(intPct)) {
      els.progressTrack.setAttribute('aria-valuenow', String(intPct));
    }
  }
  const curStr = formatTime(cur);
  if (curStr !== lastTimeCurStr) {
    lastTimeCurStr = curStr;
    els.timeCurrent.textContent = curStr;
  }
  const totStr = formatTime(dur);
  if (totStr !== lastTimeTotStr) {
    lastTimeTotStr = totStr;
    els.timeTotal.textContent = totStr;
  }
}

function seekFromPointer(clientX) {
  const rect = els.progressTrack.getBoundingClientRect();
  const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  els.progressFill.style.width = `${ratio * 100}%`;
  els.progressThumb.style.left = `${ratio * 100}%`;
  const dur = getPlaybackDuration();
  if (dur > 0) {
    const newTime = ratio * dur;
    setPlaybackTime(newTime, true);
    els.timeCurrent.textContent = formatTime(newTime);
    syncLyrics(true);
  }
}

// Local File & LRC Ingestion
const AUDIO_EXT = /\.(mp3|flac|wav|ogg|m4a|aac|opus|webm)$/i;
const LRC_EXT = /\.(lrc|txt)$/i;

async function handleImportedFiles(fileList) {
  const files = Array.from(fileList || []);
  if (files.length === 0) return;

  const audioFiles = files.filter((f) => AUDIO_EXT.test(f.name) || f.type.startsWith('audio/'));
  const lrcFiles = files.filter((f) => LRC_EXT.test(f.name));

  const lrcMap = new Map();
  for (const lf of lrcFiles) {
    const base = lf.name.replace(/\.[^/.]+$/, '').toLowerCase();
    lrcMap.set(base, await lf.text());
  }

  // If only .lrc file dropped, bind it to current active track
  if (audioFiles.length === 0 && lrcFiles.length > 0) {
    const text = await lrcFiles[0].text();
    const parsed = parseLrc(text);
    const current = state.tracks[state.currentIndex];
    if (current) {
      current.lyrics = parsed;
      renderLyrics(parsed);
    }
    return;
  }

  const newTracks = [];
  for (const af of audioFiles) {
    let meta = {
      title: af.name.replace(/\.[^/.]+$/, ''),
      artist: 'Local Audio',
      album: '',
      coverUrl: null,
      lyrics: [],
    };
    try {
      meta = await parseAudioMetadata(af);
    } catch {
      // Fallback to filename metadata if tag parsing fails
    }

    const base = af.name.replace(/\.[^/.]+$/, '').toLowerCase();
    const matchedLrc = lrcMap.get(base);
    const lyrics = matchedLrc ? parseLrc(matchedLrc) : meta.lyrics;

    const coverUrl =
      meta.coverUrl ||
      generateProceduralCover(meta.title, meta.artist, {
        c1: '#122238',
        c2: '#234c78',
        c3: '#0c1626',
        accent: '#6dc4ff',
        badge: 'HI-FI',
      });

    const extMatch = af.name.match(/\.([^/.]+)$/);
    newTracks.push({
      id: `local-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      title: meta.title,
      artist: meta.artist,
      album: meta.album,
      genre: meta.genre || '',
      fileExt: extMatch ? extMatch[1].toLowerCase() : 'mp3',
      coverUrl,
      audioUrl: URL.createObjectURL(af),
      lyrics,
      liked: false,
    });
  }

  appendImportedTracks(newTracks);
}

function filenameToTrackMeta(fileName) {
  const base = String(fileName || 'Unknown Track').replace(/\.[^/.]+$/, '').trim();
  const parts = base.split(/\s+-\s+/);
  if (parts.length >= 2) {
    const artist = parts[0].trim() || 'Local Audio';
    const title = parts.slice(1).join(' - ').trim() || base;
    return { title, artist };
  }
  return { title: base || 'Unknown Track', artist: 'Local Audio' };
}

function appendImportedTracks(newTracks) {
  if (!newTracks || newTracks.length === 0) {
    const hint = document.getElementById('dropHint');
    if (hint) hint.textContent = 'No supported audio files found in selection';
    return;
  }
  const insertIdx = state.libraryTracks.length;
  state.libraryTracks.push(...newTracks);
  state.tracks = [...state.libraryTracks];
  const activePl = state.playlists.find((p) => p.id === state.activePlaylistId);
  if (activePl && !activePl.system) {
    activePl.trackIds = activePl.trackIds || [];
    newTracks.forEach((t) => activePl.trackIds.push(t.id));
    OfflineStore.saveCustomPlaylists(state.playlists, state.libraryTracks).catch(() => {});
    scheduleAutoBackup();
  }
  renderQueue();
  renderLibrary();
  loadTrack(insertIdx, true);
  const msg = `Loaded ${newTracks.length} track${newTracks.length === 1 ? '' : 's'}`;
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = msg;
  showToast(msg, 'success');
}

async function importNativeEntries(entries, sourceLabel = '') {
  if (!Array.isArray(entries) || entries.length === 0) return;
  const newTracks = [];
  for (const item of entries) {
    const fileName = item.fileName || item.file_name || 'Unknown Track';
    const ext = (item.ext || (fileName.match(/\.([^/.]+)$/)?.[1] || 'mp3')).toLowerCase();
    const { title, artist } = filenameToTrackMeta(fileName);
    let audioUrl = item.audioUrl || item.audio_url || '';
    if (audioUrl.startsWith('/') && Desktop?.apiUrl) {
      audioUrl = await Desktop.apiUrl(audioUrl);
    }
    const id = item.id ? `native-${item.id}` : `native-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const coverUrl = generateProceduralCover(title, artist, {
      c1: '#122238',
      c2: '#234c78',
      c3: '#0c1626',
      accent: '#6dc4ff',
      badge: ext.toUpperCase().slice(0, 5),
    });
    newTracks.push({
      id,
      source: 'local',
      title,
      artist,
      album: sourceLabel || '',
      genre: '',
      fileExt: ext,
      coverUrl,
      audioUrl,
      lrcPath: item.lrcPath || item.lrc_path || null,
      lyrics: [],
      liked: state.favoriteIds.has(id),
    });
  }
  appendImportedTracks(newTracks);
}

// Main render loop: sleeps when idle & caps normal playback at ~30fps (disc) / ~20fps (visualizer)
// so 120Hz/144Hz monitors don't hammer WebKitGTK's main thread.
function tick(now) {
  rafId = null;
  const dt = Math.min(0.1, Math.max(0, (now - state.lastFrameTime) / 1000));
  state.lastFrameTime = now;

  // Silence scratch sound immediately if user pauses hand on the platter
  if (state.isScratching && scratchMasterGain && audioCtx && now - state.scratchLastMove > 65) {
    scratchMasterGain.gain.setTargetAtTime(0, audioCtx.currentTime, 0.025);
  }

  const activeViz = state.isPlaying || state.isScratching;
  const renderVisuals = !document.hidden && state.activeTab === 'now-playing';
  if (renderVisuals) {
    if (state.isPlaying && !state.isScratching) {
      state.discAngle = (state.discAngle + dt * 26 * state.spinSpeed) % 360;
      if (Math.abs(state.discAngle - lastRenderedAngle) >= 0.25) {
        lastRenderedAngle = state.discAngle;
        els.discPlatter.style.transform = `rotate(${state.discAngle.toFixed(1)}deg)`;
      }
    }

    if (!vizSettled && (now - lastVizTime >= 50 || !activeViz)) {
      lastVizTime = now;
      if (analyser && freqData && activeViz) {
        analyser.getByteFrequencyData(freqData);
      }
      const res = visualizer.draw(activeViz ? freqData : null, activeViz);
      const energy = res?.energy || 0;
      vizSettled = Boolean(res?.settled);
      if (els.discHalo) {
        const scale = 1 + energy * 0.12;
        if (Math.abs(scale - lastHaloScale) >= 0.008) {
          lastHaloScale = scale;
          els.discHalo.style.transform = `scale(${scale.toFixed(3)})`;
        }
      }
    }
  }

  const track = getCurrentTrack();

  if (state.isPlaying && !state.isScratching) {
    StatsTracker.recordTick(track, dt);
    if (state.activeTab === 'stats' && now - state.statsLastUiRefresh > 1000) {
      state.statsLastUiRefresh = now;
      renderStatsView();
    }
    if (els.chkSponsorBlock?.checked && state.sponsorSegments.length > 0) {
      const t = audio.currentTime || 0;
      const hit = state.sponsorSegments.find((s) => t >= s.start && t < s.end - 0.35);
      if (hit) {
        const key = `${track?.id}:${hit.start}`;
        if (state.lastSkippedSegmentKey !== key) {
          state.lastSkippedSegmentKey = key;
          audio.currentTime = hit.end;
          const hint = document.getElementById('dropHint');
          if (hint) hint.textContent = `SponsorBlock: skipped ${hit.category}`;
        }
      }
    }
    syncLyrics(false);
  }

  const keepRunning = !document.hidden && (activeViz || (renderVisuals && !vizSettled));
  if (keepRunning) {
    if (state.isScratching) {
      rafId = requestAnimationFrame(tick);
    } else {
      tickTimerId = setTimeout(() => {
        tickTimerId = null;
        if (!document.hidden && rafId === null) {
          rafId = requestAnimationFrame(tick);
        }
      }, renderVisuals ? 32 : 250);
    }
  }
}

// Interactive Turntable Vinyl Scratching on #discPlatter
function getDiscPointerAngle(clientX, clientY) {
  const rect = els.discPlatter.getBoundingClientRect();
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;
  return (Math.atan2(clientY - cy, clientX - cx) * 180) / Math.PI;
}

function updateScratchSound(degPerSec, isForward) {
  if (!audioCtx || !scratchMasterGain || !scratchFilter || !scratchOsc) return;
  const now = audioCtx.currentTime;
  const speedNorm = Math.min(1, degPerSec / 650);
  const vol = Math.min(0.42, speedNorm * 0.40) * Math.max(0.25, audio.volume);
  const centerFreq = (isForward ? 520 : 380) + speedNorm * (isForward ? 1900 : 1450);
  const oscFreq = (isForward ? 115 : 88) + speedNorm * (isForward ? 280 : 210);

  scratchFilter.frequency.setTargetAtTime(centerFreq, now, 0.015);
  scratchOsc.frequency.setTargetAtTime(oscFreq, now, 0.015);
  scratchMasterGain.gain.setTargetAtTime(vol, now, 0.012);
}

els.discPlatter.addEventListener('dragstart', (e) => e.preventDefault());

els.discPlatter.addEventListener('pointerdown', (e) => {
  if (e.button !== 0 && e.pointerType === 'mouse') return;
  e.preventDefault();
  ensureAudioGraph();
  state.isScratching = true;
  scheduleTick(true);
  state.wasPlayingBeforeScratch = state.isPlaying;
  state.scratchVirtualTime = getPlaybackTime();
  state.scratchLastCommit = 0;
  state.scratchLastAngle = getDiscPointerAngle(e.clientX, e.clientY);
  state.scratchLastTime = performance.now();
  state.scratchLastMove = state.scratchLastTime;

  if (state.isPlaying) {
    audio.pause();
  }
  els.discPlatter.classList.add('scratching');
  els.discPlatter.setPointerCapture(e.pointerId);
});

els.discPlatter.addEventListener('pointermove', (e) => {
  if (!state.isScratching) return;
  const now = performance.now();
  const angle = getDiscPointerAngle(e.clientX, e.clientY);
  let deltaDeg = angle - state.scratchLastAngle;

  // Shortest signed wrap across -180 / +180 boundary
  if (deltaDeg > 180) deltaDeg -= 360;
  if (deltaDeg < -180) deltaDeg += 360;

  const dt = Math.max(0.004, (now - state.scratchLastTime) / 1000);
  state.scratchLastAngle = angle;
  state.scratchLastTime = now;

  if (Math.abs(deltaDeg) < 0.15) return;
  state.scratchLastMove = now;

  // Rotate platter directly with pointer
  state.discAngle = (state.discAngle + deltaDeg + 360) % 360;
  els.discPlatter.style.transform = `rotate(${state.discAngle.toFixed(2)}deg)`;

  // Clockwise (+deltaDeg) scrubs forward; counter-clockwise (-deltaDeg) scrubs backward
  const secPerDeg = 12 / 360;
  const dur = getPlaybackDuration();
  if (dur > 0) {
    state.scratchVirtualTime = Math.min(dur, Math.max(0, state.scratchVirtualTime + deltaDeg * secPerDeg));
    const pct = Math.min(100, (state.scratchVirtualTime / dur) * 100);
    els.progressFill.style.width = `${pct}%`;
    els.progressThumb.style.left = `${pct}%`;
    els.timeCurrent.textContent = formatTime(state.scratchVirtualTime);
    if (now - state.scratchLastCommit > 60) {
      setPlaybackTime(state.scratchVirtualTime);
      state.scratchLastCommit = now;
    }
    syncLyrics(true);
  }

  const degPerSec = Math.abs(deltaDeg) / dt;
  updateScratchSound(degPerSec, deltaDeg > 0);
});

function endScratch(e) {
  if (!state.isScratching) return;
  state.isScratching = false;
  els.discPlatter.classList.remove('scratching');
  if (e && els.discPlatter.hasPointerCapture && els.discPlatter.hasPointerCapture(e.pointerId)) {
    els.discPlatter.releasePointerCapture(e.pointerId);
  }

  if (Number.isFinite(state.scratchVirtualTime)) {
    setPlaybackTime(state.scratchVirtualTime);
    updateProgressUI();
    syncLyrics(true);
  }

  if (scratchMasterGain && audioCtx) {
    scratchMasterGain.gain.setTargetAtTime(0, audioCtx.currentTime, 0.02);
  }

  if (state.wasPlayingBeforeScratch) {
    audio.play().catch(() => {});
  }
  syncNowPlayingMeta();
}

els.discPlatter.addEventListener('pointerup', endScratch);
els.discPlatter.addEventListener('pointercancel', endScratch);

// Event Wiring
els.btnPlay.addEventListener('click', () => togglePlay());
els.btnPrev.addEventListener('click', () => nextTrack(-1));
els.btnNext.addEventListener('click', () => nextTrack(1));

els.btnLike.addEventListener('click', () => {
  const track = state.tracks[state.currentIndex];
  if (!track) return;
  track.liked = !track.liked;
  if (track.liked) state.favoriteIds.add(track.id);
  else state.favoriteIds.delete(track.id);
  els.btnLike.classList.toggle('liked', track.liked);
  els.btnLike.setAttribute('aria-pressed', String(track.liked));
  scheduleAutoBackup();
});

els.btnMode.addEventListener('click', () => {
  state.modeIndex = (state.modeIndex + 1) % PLAY_MODES.length;
  const mode = PLAY_MODES[state.modeIndex];
  els.btnMode.title = `Playback mode: ${MODE_LABELS[mode]}`;
  els.btnMode.style.color = mode === 'loop' ? '' : 'var(--accent)';
});

els.btnQueue.addEventListener('click', () => {
  const isOpen = els.queueDrawer.classList.toggle('open');
  els.queueDrawer.setAttribute('aria-hidden', String(!isOpen));
});

els.btnCloseQueue.addEventListener('click', () => {
  els.queueDrawer.classList.remove('open');
  els.queueDrawer.setAttribute('aria-hidden', 'true');
});

els.btnTranslate.addEventListener('click', async () => {
  state.showTranslation = !state.showTranslation;
  els.btnTranslate.classList.toggle('active', state.showTranslation);
  els.lyricsList.classList.toggle('hide-translation', !state.showTranslation);
  if (state.showTranslation) {
    const track = getCurrentTrack();
    if (track && Array.isArray(track.lyrics) && track.lyrics.length > 0 && !track.lyrics.some((l) => l.secondary)) {
      await SimpMusic.translateLyricsIfNeeded(track.lyrics);
      if (getCurrentTrack()?.id === track.id) {
        renderLyrics(track.lyrics);
      }
    }
  }
});

els.btnMore.addEventListener('click', (e) => {
  e.stopPropagation();
  els.optionsPopover.classList.toggle('hidden');
});

document.addEventListener('click', (e) => {
  if (!els.optionsPopover.contains(e.target) && e.target !== els.btnMore) {
    els.optionsPopover.classList.add('hidden');
  }
});

els.btnOffsetMinus.addEventListener('click', () => {
  state.lyricOffset = Number((state.lyricOffset - 0.5).toFixed(1));
  els.offsetValue.textContent = `${state.lyricOffset > 0 ? '+' : ''}${state.lyricOffset.toFixed(1)}s`;
  syncLyrics(true);
});

els.btnOffsetPlus.addEventListener('click', () => {
  state.lyricOffset = Number((state.lyricOffset + 0.5).toFixed(1));
  els.offsetValue.textContent = `${state.lyricOffset > 0 ? '+' : ''}${state.lyricOffset.toFixed(1)}s`;
  syncLyrics(true);
});

els.spinSpeedSlider.addEventListener('input', (e) => {
  state.spinSpeed = parseFloat(e.target.value);
});

els.vizGainSlider.addEventListener('input', (e) => {
  visualizer.setGain(parseFloat(e.target.value));
  scheduleTick(true);
});

els.volumeSlider.addEventListener('input', (e) => {
  const v = parseFloat(e.target.value);
  audio.volume = v;
  state.muted = v === 0;
  if (v > 0) state.lastVolume = v;
});

els.btnMute.addEventListener('click', setToggleMute);

// Progress Scrubbing
els.progressTrack.addEventListener('pointerdown', (e) => {
  state.isDraggingProgress = true;
  els.progressTrack.classList.add('dragging');
  els.progressTrack.setPointerCapture(e.pointerId);
  seekFromPointer(e.clientX);
});

els.progressTrack.addEventListener('pointermove', (e) => {
  if (!state.isDraggingProgress) return;
  seekFromPointer(e.clientX);
});

els.progressTrack.addEventListener('pointerup', () => {
  state.isDraggingProgress = false;
  els.progressTrack.classList.remove('dragging');
});

// Pause auto-scroll briefly when user scrolls lyrics manually
els.lyricsViewport.addEventListener(
  'wheel',
  () => {
    state.userScrollingLyrics = true;
    clearTimeout(state.userScrollTimer);
    state.userScrollTimer = setTimeout(() => {
      state.userScrollingLyrics = false;
      syncLyrics(true);
    }, 3000);
  },
  { passive: true }
);

// Audio element events
audio.addEventListener('timeupdate', updateProgressUI);
audio.addEventListener('loadedmetadata', () => {
  updateProgressUI();
  syncNowPlayingMeta();
});
audio.addEventListener('play', () => {
  if (!state.isScratching) syncNowPlayingMeta();
});
audio.addEventListener('playing', () => {
  state.consecutivePlayErrors = 0;
});
audio.addEventListener('pause', () => {
  if (!state.isScratching) syncNowPlayingMeta();
});
audio.addEventListener('ended', () => {
  if (PLAY_MODES[state.modeIndex] === 'single') {
    audio.currentTime = 0;
    togglePlay(true);
  } else {
    nextTrack(1);
  }
});
audio.addEventListener('error', async () => {
  const curSrc = audio.getAttribute('src') || '';
  if (!curSrc) return;
  const code = audio.error?.code;
  const detail = String(audio.error?.message || '').trim();
  const track = getCurrentTrack();
  const errGen = state.loadGen;
  const vid = track?.videoId || (String(track?.id || '').startsWith('ytm-') ? String(track.id).slice(4) : '');

  // Auto-recover once if a blob: or stale stream URL fails on a YouTube Music track
  if (vid && state.lastAudioRecoveryKey !== `${track.id}:${curSrc}`) {
    state.lastAudioRecoveryKey = `${track.id}:${curSrc}`;
    try {
      const res = await SimpMusic.resolveYtmStream(vid);
      if (errGen !== state.loadGen) return;
      if (res?.audioUrl && res.audioUrl !== curSrc && getCurrentTrack()?.id === track.id) {
        track.audioUrl = res.audioUrl;
        track.fileExt = res.fileExt || track.fileExt || 'm4a';
        audio.src = res.audioUrl;
        audio.load();
        if (state.isPlaying || state.autoAdvanceOnError) {
          await audio.play().catch(() => {});
        }
        return;
      }
    } catch {
      // Fall through to surfacing the real playback error below
    }
  }
  if (errGen !== state.loadGen) return;

  let msg;
  if (detail && /502/.test(detail) && vid) {
    msg = `YouTube blocked "${track?.title || 'track'}" (502 / 403) — try enabling YouTube Cookies in Settings`;
  } else if (detail) {
    msg = `Playback error (${code || '?'}): ${detail}`;
  } else if (code === 4) {
    msg = 'Audio source not supported or unavailable (check GStreamer plugins or re-download track)';
  } else if (code === 3) {
    msg = 'Audio decode error — install GStreamer plugins (gst-plugins-good, gst-libav)';
  } else if (code === 2) {
    msg = 'Audio stream network error';
  } else {
    msg = 'Audio playback error';
  }
  const skipped = scheduleErrorSkip(errGen);
  const finalMsg = skipped ? `${msg} — skipping` : msg;
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = finalMsg;
  showToast(finalMsg, 'error');
});

// File / Folder / LRC triggers (native pickers in Tauri, <label for="..."> fallback in browser)
els.btnLoadLrc.addEventListener('click', () => els.lrcInput.click());

async function triggerNativeFilePicker() {
  if (!Desktop?.pickAudioFiles) return;
  try {
    const picked = await Desktop.pickAudioFiles();
    const list = Array.isArray(picked) ? picked : picked?.tracks || [];
    if (list.length > 0) {
      await importNativeEntries(list);
    }
  } catch (err) {
    showToast(`Failed to open files: ${err.message || err}`, 'error');
  }
}

async function triggerNativeFolderPicker() {
  if (!Desktop?.pickMusicFolder) return;
  try {
    const res = await Desktop.pickMusicFolder();
    if (!res) return;
    const list = Array.isArray(res) ? res : res?.tracks || [];
    const folderName = res?.dir ? res.dir.split(/[\\/]/).filter(Boolean).pop() || '' : '';
    if (list.length > 0) {
      await importNativeEntries(list, folderName);
      showToast(`Scanned ${list.length} track${list.length === 1 ? '' : 's'}${folderName ? ` from ${folderName}` : ''}`, 'info');
    } else {
      showToast('No supported audio files found in selected folder', 'warning');
    }
  } catch (err) {
    showToast(`Failed to scan folder: ${err.message || err}`, 'error');
  }
}

if (Desktop?.isTauri?.()) {
  els.btnAddFiles?.addEventListener('click', (e) => {
    e.preventDefault();
    triggerNativeFilePicker();
  });
  els.btnAddFiles?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      triggerNativeFilePicker();
    }
  });
  els.btnAddFolder?.addEventListener('click', (e) => {
    e.preventDefault();
    triggerNativeFolderPicker();
  });
  els.btnAddFolder?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      triggerNativeFolderPicker();
    }
  });
}

els.fileInput.addEventListener('change', (e) => {
  handleImportedFiles(e.target.files);
  e.target.value = '';
});
els.folderInput.addEventListener('change', (e) => {
  handleImportedFiles(e.target.files);
  e.target.value = '';
});
els.lrcInput.addEventListener('change', (e) => {
  handleImportedFiles(e.target.files);
  e.target.value = '';
});

// Drag and drop anywhere
let dragCounter = 0;
window.addEventListener('dragenter', (e) => {
  e.preventDefault();
  dragCounter++;
  els.dropOverlay.classList.remove('hidden');
});
window.addEventListener('dragleave', (e) => {
  e.preventDefault();
  dragCounter = Math.max(0, dragCounter - 1);
  if (dragCounter === 0) {
    els.dropOverlay.classList.add('hidden');
  }
});
window.addEventListener('dragover', (e) => e.preventDefault());
window.addEventListener('drop', (e) => {
  e.preventDefault();
  dragCounter = 0;
  els.dropOverlay.classList.add('hidden');
  handleImportedFiles(e.dataTransfer?.files);
});

// Keyboard shortcuts
function isEditableTarget(target) {
  if (!target) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || Boolean(target.isContentEditable);
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    if (els.spotifyImportModal && !els.spotifyImportModal.classList.contains('hidden')) {
      closeSpotifyModal();
      return;
    }
    if (els.settingsModal && !els.settingsModal.classList.contains('hidden')) {
      closeSettingsModal();
      return;
    }
    if (els.eqModal && !els.eqModal.classList.contains('hidden')) {
      els.eqModal.classList.add('hidden');
      return;
    }
    if (els.optionsPopover && !els.optionsPopover.classList.contains('hidden')) {
      els.optionsPopover.classList.add('hidden');
      return;
    }
    if (els.queueDrawer && els.queueDrawer.classList.contains('open')) {
      els.queueDrawer.classList.remove('open');
      els.queueDrawer.setAttribute('aria-hidden', 'true');
      return;
    }
    return;
  }

  if ((e.ctrlKey || e.metaKey) && e.key === ',') {
    e.preventDefault();
    openSettingsModal();
    return;
  }

  if (isEditableTarget(e.target)) return;

  if ((e.ctrlKey || e.metaKey) && e.code === 'ArrowRight') {
    e.preventDefault();
    nextTrack(1);
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.code === 'ArrowLeft') {
    e.preventDefault();
    nextTrack(-1);
    return;
  }

  if (e.code === 'Space') {
    e.preventDefault();
    togglePlay();
  } else if (e.code === 'ArrowRight') {
    setPlaybackTime(getPlaybackTime() + 5, true);
    updateProgressUI();
    syncLyrics(true);
    syncNowPlayingMeta();
  } else if (e.code === 'ArrowLeft') {
    setPlaybackTime(getPlaybackTime() - 5, true);
    updateProgressUI();
    syncLyrics(true);
    syncNowPlayingMeta();
  }
});

// Tab & Playlist wiring
els.tabNowPlaying.addEventListener('click', () => switchTab('now-playing'));
els.tabDashboard.addEventListener('click', () => switchTab('dashboard'));
els.tabLibrary.addEventListener('click', () => switchTab('library'));
els.tabStats.addEventListener('click', () => switchTab('stats'));
els.btnRefreshDashboard.addEventListener('click', () => renderDashboardView(true));
if (els.dashFilterBar) {
  els.dashFilterBar.addEventListener('click', (e) => {
    const btn = e.target.closest('.dash-pill');
    if (btn?.dataset?.filter) applyDashboardFilter(btn.dataset.filter);
  });
}
[
  [els.btnShowAllRecents, els.dashRecents],
  [els.btnShowAllRelated, els.dashRelated],
  [els.btnShowAllGenre, els.dashGenrePicks],
  [els.btnShowAllRec, els.dashRecommended],
].forEach(([btn, shelf]) => {
  if (btn && shelf) {
    btn.addEventListener('click', () => {
      const expanded = shelf.classList.toggle('expanded');
      btn.textContent = expanded ? 'Show less' : 'Show all';
    });
  }
});
if (els.btnShowAllMixes) {
  els.btnShowAllMixes.addEventListener('click', () => {
    if (els.dashDailyMixes?.children?.length) {
      els.dashSectionRecommended?.scrollIntoView({ behavior: 'smooth' });
    }
  });
}

function setStatsMode(mode) {
  state.statsMode = mode;
  els.btnStatsMonth.classList.toggle('active', mode === 'month');
  els.btnStatsYear.classList.toggle('active', mode === 'year');
  els.btnStatsAll.classList.toggle('active', mode === 'all');
  const nowKeys = StatsTracker.getDateKeys();
  state.statsPeriodKey = mode === 'month' ? nowKeys.month : mode === 'year' ? nowKeys.year : 'all';
  renderStatsView();
}

els.btnStatsMonth.addEventListener('click', () => setStatsMode('month'));
els.btnStatsYear.addEventListener('click', () => setStatsMode('year'));
els.btnStatsAll.addEventListener('click', () => setStatsMode('all'));
els.statsPeriodSelect.addEventListener('change', () => {
  state.statsPeriodKey = els.statsPeriodSelect.value;
  renderStatsView();
});
els.btnResetStats.addEventListener('click', () => {
  if (window.confirm('Clear all recorded listening stats?')) {
    StatsTracker.resetStats();
    scheduleAutoBackup();
    renderStatsView();
  }
});
els.btnNewPlaylist.addEventListener('click', () => {
  const name = window.prompt('New playlist name:', `Playlist ${state.playlists.length - 1}`);
  if (!name || !name.trim()) return;
  const id = `pl-${Date.now()}`;
  state.playlists.push({ id, name: name.trim(), system: false, trackIds: [] });
  state.activePlaylistId = id;
  OfflineStore.saveCustomPlaylists(state.playlists, state.libraryTracks).catch(() => {});
  scheduleAutoBackup();
  renderLibrary();
});
function shuffleArray(arr) {
  const copy = [...arr];
  for (let i = copy.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [copy[i], copy[j]] = [copy[j], copy[i]];
  }
  return copy;
}

function playPlaylistList(list, startIndex = 0, shuffle = false) {
  if (!list || list.length === 0) return;
  state.consecutivePlayErrors = 0;
  if (shuffle) {
    const playable = list.filter(isTrackPlayable);
    const pool = playable.length > 0 ? playable : list;
    state.tracks = shuffleArray(pool);
    state.modeIndex = 2; // shuffle
    els.btnMode.title = `Playback mode: ${MODE_LABELS.shuffle}`;
    els.btnMode.style.color = 'var(--accent)';
    loadTrack(0, true);
  } else {
    state.tracks = [...list];
    loadTrack(Math.max(0, Math.min(list.length - 1, startIndex)), true);
  }
  switchTab('now-playing');
}

els.btnShuffleAll.addEventListener('click', () => {
  const list = getPlaylistTracks(state.activePlaylistId);
  playPlaylistList(list, 0, true);
});

els.btnPlayAll.addEventListener('click', () => {
  const list = getPlaylistTracks(state.activePlaylistId);
  playPlaylistList(list, 0, false);
});

// Offline Store, Download Actions & Service Worker
function updateNetworkBadge() {
  if (!els.networkBadge) return;
  const online = navigator.onLine !== false;
  els.networkBadge.textContent = online ? 'Online' : 'Offline';
  els.networkBadge.classList.toggle('online', online);
  els.networkBadge.classList.toggle('offline', !online);
}

function updateOfflineButton(track) {
  if (!els.btnOfflineTrack || !track) return;
  const saved = state.offlineIds.has(track.id);
  els.btnOfflineTrack.classList.toggle('saved-offline', saved);
  els.btnOfflineTrack.title = saved ? 'Saved offline (click to remove)' : 'Save track offline';
}

async function refreshOfflineLibrary() {
  try {
    const saved = await OfflineStore.getAllOfflineTracks();
    const playableSaved = saved.filter((t) => t.hasOfflineAudio);
    state.offlineTracks = playableSaved;
    state.offlineIds = new Set(playableSaved.map((t) => t.id));
    const savedMap = new Map(playableSaved.map((t) => [t.id, t]));

    // Hydrate offline audio onto matching library/queue tracks & add to All Songs
    [...state.libraryTracks, ...state.tracks].forEach((t) => {
      const hit = savedMap.get(t.id);
      if (hit) {
        if (hit.audioUrl && (!t.audioUrl || !/\/downloads\//i.test(t.audioUrl) || /\/downloads\//i.test(hit.audioUrl))) {
          t.audioUrl = hit.audioUrl;
        }
        t.fileExt = hit.fileExt;
        t.hasOfflineAudio = true;
        if (!t.videoId && hit.videoId) t.videoId = hit.videoId;
        if (!t.coverUrl && hit.coverUrl) t.coverUrl = hit.coverUrl;
        if ((!t.lyrics || t.lyrics.length === 0) && hit.lyrics?.length) t.lyrics = hit.lyrics;
      }
    });

    playableSaved.forEach((t) => {
      if (!state.libraryTracks.some((ex) => ex.id === t.id)) {
        state.libraryTracks.push(t);
      }
    });
    renderLibrary();
    updateOfflineButton(getCurrentTrack());
  } catch {
    // IndexedDB unavailable
  }
}

async function toggleTrackOffline(track) {
  if (!track) return;
  const hint = document.getElementById('dropHint');
  try {
    if (state.offlineIds.has(track.id)) {
      await OfflineStore.removeOfflineTrack(track.id);
      track.hasOfflineAudio = false;
      if (hint) hint.textContent = `Removed "${track.title}" from offline storage`;
    } else {
      if (hint) hint.textContent = `Downloading "${track.title}" audio...`;
      if (track.source === 'ytm' && navigator.onLine !== false && (!track.lyrics || track.lyrics.length === 0)) {
        const fetched = await SimpMusic.fetchMultiSourceLyrics(track.title, track.artist, track.album, track.durationSec);
        if (fetched.length > 0) track.lyrics = fetched;
      }
      await OfflineStore.saveTrackOffline(track);
      if (hint) hint.textContent = `Downloaded "${track.title}" for offline playback`;
      showToast(`Downloaded "${track.title}"`, 'success');
    }
    await refreshOfflineLibrary();
  } catch (err) {
    if (hint) hint.textContent = `Download failed: ${err.message}`;
    showToast(`Download failed: ${err.message}`, 'error');
  }
}

els.btnOfflineTrack.addEventListener('click', () => {
  toggleTrackOffline(getCurrentTrack());
});

els.btnExportAudio.addEventListener('click', async () => {
  const track = getCurrentTrack();
  const hint = document.getElementById('dropHint');
  const ok = await OfflineStore.downloadTrackFileToDisk(track);
  if (!ok && hint) {
    hint.textContent = 'Download the track first with ↓ before saving file to disk.';
    showToast('Download the track first before exporting to disk.', 'warning');
  } else if (ok && hint) {
    hint.textContent = `Saved "${track.title}" to disk`;
    showToast(`Exported "${track.title}"`, 'success');
  }
});

let batchAbort = false;
let batchRunning = false;

els.btnDownloadPlaylist.addEventListener('click', async () => {
  const hint = document.getElementById('dropHint');
  if (batchRunning) {
    batchAbort = true;
    if (hint) hint.textContent = 'Canceling playlist download...';
    return;
  }
  const list = getPlaylistTracks(state.activePlaylistId);
  if (list.length === 0) return;

  batchRunning = true;
  batchAbort = false;
  els.btnDownloadPlaylist.textContent = 'Cancel';
  let audioSaved = 0;

  for (let i = 0; i < list.length; i++) {
    if (batchAbort) break;
    const t = list[i];
    if (state.offlineIds.has(t.id)) {
      audioSaved++;
      continue;
    }
    if (hint) hint.textContent = `Downloading ${i + 1}/${list.length}: ${t.title}...`;
    try {
      if (t.source === 'ytm' && navigator.onLine !== false && (!t.lyrics || t.lyrics.length === 0)) {
        const fetched = await SimpMusic.fetchMultiSourceLyrics(t.title, t.artist, t.album, t.durationSec);
        if (fetched.length > 0) t.lyrics = fetched;
      }
      const rec = await OfflineStore.saveTrackOffline(t);
      if (rec.hasOfflineAudio) {
        audioSaved++;
        await refreshOfflineLibrary();
      }
    } catch {
      // Skip failed track and continue batch
    }
  }

  batchRunning = false;
  els.btnDownloadPlaylist.textContent = 'Download';
  if (hint) {
    const doneMsg = batchAbort
      ? `Download canceled (${audioSaved} tracks saved offline)`
      : `Downloaded ${audioSaved} playable track${audioSaved === 1 ? '' : 's'} offline`;
    hint.textContent = doneMsg;
    showToast(doneMsg, batchAbort ? 'warning' : 'success');
  }
});

window.addEventListener('online', () => {
  updateNetworkBadge();
  preloadYtmCharts();
});
window.addEventListener('offline', updateNetworkBadge);

if ('serviceWorker' in navigator) {
  navigator.serviceWorker.getRegistrations().then((regs) => {
    regs.forEach((r) => r.unregister().catch(() => {}));
  }).catch(() => {});
}

// YouTube Music Search, Equalizer, Speed & Sleep Timer Wiring
async function runYtmSearch() {
  const q = els.ytmSearchInput.value.trim();
  if (!q) return;
  const spotifyUrl = extractSpotifyCollectionUrl(q);
  if (spotifyUrl) {
    els.ytmSearchInput.value = '';
    await importSpotifyPlaylist(spotifyUrl);
    return;
  }
  StatsTracker.recordSearchQuery(q);
  scheduleAutoBackup();
  state.dashboardData = null;
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = `Searching YouTube Music for "${q}"...`;
  try {
    state.ytmSearchResults = await SimpMusic.searchYtmSongs(q);
    state.activePlaylistId = 'ytm-search';
    renderLibrary();
    if (hint) hint.textContent = `Found ${state.ytmSearchResults.length} YouTube Music tracks`;
  } catch (err) {
    if (hint) hint.textContent = `YT Music search error: ${err.message}`;
  }
}

async function preloadYtmCharts() {
  if (navigator.onLine === false || state.ytmHomeTracks.length > 0) return;
  try {
    state.ytmHomeTracks = await SimpMusic.fetchYtmHome();
    if (state.activeTab === 'library') renderLibrary();
  } catch {
    // User can retry by clicking YT Music Charts
  }
}

function applyEqGains(gains, presetName = null) {
  state.eqGains = [...gains];
  state.eqFilters.forEach((f, idx) => {
    if (audioCtx) {
      f.gain.setTargetAtTime(gains[idx] || 0, audioCtx.currentTime, 0.02);
    } else {
      f.gain.value = gains[idx] || 0;
    }
  });
  SimpMusic.saveEqState(state.eqGains, presetName);
}

function renderEqModal() {
  if (!els.eqPresetSelect || !els.eqBands) return;
  els.eqPresetSelect.innerHTML = '';
  const savedPreset = SimpMusic.getSavedPresetName();
  Object.keys(SimpMusic.EQ_PRESETS).forEach((name) => {
    const opt = document.createElement('option');
    opt.value = name;
    opt.textContent = name;
    if (name === savedPreset) opt.selected = true;
    els.eqPresetSelect.appendChild(opt);
  });

  els.eqBands.innerHTML = '';
  SimpMusic.EQ_LABELS.forEach((label, idx) => {
    const band = document.createElement('div');
    band.className = 'eq-band';

    const gainLbl = document.createElement('span');
    gainLbl.className = 'eq-gain-label';
    const gVal = state.eqGains[idx] || 0;
    gainLbl.textContent = `${gVal > 0 ? '+' : ''}${gVal.toFixed(0)}dB`;

    const wrap = document.createElement('div');
    wrap.className = 'eq-slider-wrap';
    const slider = document.createElement('input');
    slider.type = 'range';
    slider.className = 'eq-slider';
    slider.min = '-12';
    slider.max = '12';
    slider.step = '0.5';
    slider.value = String(gVal);
    slider.addEventListener('input', () => {
      const val = parseFloat(slider.value);
      gainLbl.textContent = `${val > 0 ? '+' : ''}${val.toFixed(0)}dB`;
      state.eqGains[idx] = val;
      applyEqGains(state.eqGains, 'Custom');
    });
    wrap.appendChild(slider);

    const freqLbl = document.createElement('span');
    freqLbl.className = 'eq-freq-label';
    freqLbl.textContent = label;

    band.append(gainLbl, wrap, freqLbl);
    els.eqBands.appendChild(band);
  });
}

els.btnOpenEq.addEventListener('click', () => {
  els.optionsPopover.classList.add('hidden');
  renderEqModal();
  els.eqModal.classList.remove('hidden');
});
els.btnCloseEqModal.addEventListener('click', () => els.eqModal.classList.add('hidden'));
els.eqModal.addEventListener('click', (e) => {
  if (e.target === els.eqModal) els.eqModal.classList.add('hidden');
});
els.eqPresetSelect.addEventListener('change', () => {
  const preset = SimpMusic.EQ_PRESETS[els.eqPresetSelect.value];
  if (preset) {
    applyEqGains(preset, els.eqPresetSelect.value);
    renderEqModal();
  }
});
els.btnResetEq.addEventListener('click', () => {
  applyEqGains(SimpMusic.EQ_PRESETS.Flat, 'Flat');
  renderEqModal();
});

els.speedSelect.addEventListener('change', () => {
  const rate = parseFloat(els.speedSelect.value) || 1;
  audio.playbackRate = rate;
});

els.sleepTimerSelect.addEventListener('change', () => {
  if (state.sleepTimerId) {
    clearTimeout(state.sleepTimerId);
    state.sleepTimerId = null;
  }
  const mins = parseInt(els.sleepTimerSelect.value, 10) || 0;
  const hint = document.getElementById('dropHint');
  if (mins > 0) {
    state.sleepTimerId = setTimeout(() => {
      state.sleepTimerId = null;
      els.sleepTimerSelect.value = '0';
      if (state.isPlaying) togglePlay(false);
      if (hint) hint.textContent = 'Sleep timer finished — playback paused';
    }, mins * 60 * 1000);
    if (hint) hint.textContent = `Sleep timer set for ${mins} min`;
  } else if (hint) {
    hint.textContent = 'Sleep timer cleared';
  }
});

els.btnYtmSearch.addEventListener('click', runYtmSearch);
els.ytmSearchInput.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') runYtmSearch();
});

// Spotify Playlist Link Detection & Import (copy-paste anywhere or via modal)
const SPOTIFY_COLLECTION_RE = /(?:https?:\/\/open\.spotify\.com\/(?:intl-[a-z-]+\/)?(?:embed\/)?(?:playlist|album)\/[A-Za-z0-9]{10,40}[^\s]*|spotify:(?:playlist|album):[A-Za-z0-9]{10,40})/i;
let spotifyImporting = false;

function extractSpotifyCollectionUrl(text) {
  const m = String(text || '').match(SPOTIFY_COLLECTION_RE);
  return m ? m[0].trim() : '';
}

function hydrateImportedPlaylistTracks(pl) {
  const snapList = Array.isArray(pl?.tracks) ? pl.tracks : [];
  if (snapList.length === 0) return;
  const existingMap = new Map(state.libraryTracks.map((t) => [t.id, t]));
  snapList.forEach((raw) => {
    if (!raw?.id) return;
    if (!existingMap.has(raw.id)) {
      const entry = {
        id: raw.id,
        source: raw.source || (raw.videoId ? 'ytm' : 'spotify'),
        videoId: raw.videoId || '',
        uri: raw.uri || '',
        title: raw.title || 'Unknown Track',
        artist: raw.artist || 'Unknown Artist',
        album: raw.album || pl.name || '',
        durationSec: raw.durationSec || 0,
        coverUrl: raw.coverUrl || pl.coverUrl || '',
        fileExt: raw.fileExt || 'm4a',
        lyrics: [],
        liked: state.favoriteIds.has(raw.id),
      };
      state.libraryTracks.push(entry);
      existingMap.set(entry.id, entry);
    }
  });
}

function openSpotifyModal(prefill = '') {
  if (!els.spotifyImportModal) return;
  els.spotifyImportModal.classList.remove('hidden');
  if (prefill && els.spotifyUrlInput) els.spotifyUrlInput.value = prefill;
  setInlineNote(els.spotifyImportStatus, '');
  setTimeout(() => els.spotifyUrlInput?.focus(), 20);
}

function closeSpotifyModal() {
  els.spotifyImportModal?.classList.add('hidden');
}

async function importSpotifyPlaylist(rawUrl) {
  const url = extractSpotifyCollectionUrl(rawUrl);
  if (!url) {
    setInlineNote(els.spotifyImportStatus, 'Paste a valid Spotify playlist or album link', 'error');
    showToast('Invalid Spotify playlist link', 'error');
    return;
  }
  if (spotifyImporting) {
    showToast('Already importing a Spotify playlist...', 'warning');
    return;
  }
  spotifyImporting = true;
  if (els.btnDoSpotifyImport) els.btnDoSpotifyImport.disabled = true;
  els.spotifySpinner?.classList.remove('hidden');
  if (els.spotifyImportBtnLabel) els.spotifyImportBtnLabel.textContent = 'Importing...';
  setInlineNote(els.spotifyImportStatus, 'Fetching playlist & matching songs...');
  const hint = document.getElementById('dropHint');
  if (hint) hint.textContent = 'Importing Spotify playlist...';
  showToast('Detected Spotify link — importing songs...', 'info');

  try {
    const res = await Desktop.apiPost('/api/spotify/import', { url });
    const pl = res?.playlist;
    if (!pl || !Array.isArray(pl.tracks) || pl.tracks.length === 0) {
      throw new Error(res?.error || 'Playlist returned no tracks');
    }

    hydrateImportedPlaylistTracks(pl);
    const trackIds = pl.tracks.map((t) => t.id).filter(Boolean);
    const cleanPl = {
      id: pl.id,
      name: pl.name || 'Spotify Playlist',
      sourceUrl: pl.sourceUrl || url,
      coverUrl: pl.coverUrl || '',
      system: false,
      trackIds,
      tracks: pl.tracks,
    };

    const existingIdx = state.playlists.findIndex((p) => p.id === cleanPl.id);
    if (existingIdx >= 0) {
      state.playlists[existingIdx] = cleanPl;
    } else {
      state.playlists.push(cleanPl);
    }

    state.activePlaylistId = cleanPl.id;
    await OfflineStore.saveCustomPlaylists(state.playlists, state.libraryTracks);
    scheduleAutoBackup();
    switchTab('library');
    renderLibrary();
    closeSpotifyModal();
    if (els.spotifyUrlInput) els.spotifyUrlInput.value = '';

    const capNote = pl.truncated ? ' (partial — pagination stopped early)' : '';
    const msg = `Saved "${cleanPl.name}" — ${pl.matchedCount}/${pl.totalCount} songs ready${capNote}`;
    if (hint) hint.textContent = msg;
    setInlineNote(els.spotifyImportStatus, msg, 'ok');
    showToast(msg, 'success');
  } catch (err) {
    const msg = err?.message || 'Failed to import Spotify playlist';
    if (hint) hint.textContent = `Spotify import error: ${msg}`;
    setInlineNote(els.spotifyImportStatus, msg, 'error');
    showToast(`Spotify import failed: ${msg}`, 'error');
  } finally {
    spotifyImporting = false;
    if (els.btnDoSpotifyImport) els.btnDoSpotifyImport.disabled = false;
    els.spotifySpinner?.classList.add('hidden');
    if (els.spotifyImportBtnLabel) els.spotifyImportBtnLabel.textContent = 'Import & Save';
  }
}

els.btnImportSpotify?.addEventListener('click', () => openSpotifyModal());
els.btnCloseSpotifyModal?.addEventListener('click', closeSpotifyModal);
els.spotifyImportModal?.addEventListener('click', (e) => {
  if (e.target === els.spotifyImportModal) closeSpotifyModal();
});
els.btnDoSpotifyImport?.addEventListener('click', () => {
  importSpotifyPlaylist(els.spotifyUrlInput?.value || '');
});
els.spotifyUrlInput?.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    importSpotifyPlaylist(els.spotifyUrlInput.value);
  }
});

// Auto-detect Spotify playlist/album links pasted anywhere in Lora (Ctrl+V)
window.addEventListener('paste', (e) => {
  const text = e.clipboardData?.getData('text/plain') || '';
  const spotifyUrl = extractSpotifyCollectionUrl(text);
  if (!spotifyUrl) return;
  const target = e.target;
  if (target === els.spotifyUrlInput) {
    setTimeout(() => importSpotifyPlaylist(spotifyUrl), 40);
    return;
  }
  if (target === els.ytmSearchInput || !isEditableTarget(target)) {
    e.preventDefault();
    if (target === els.ytmSearchInput) els.ytmSearchInput.value = '';
    importSpotifyPlaylist(spotifyUrl);
  }
});

// Desktop Settings Modal & Persistent State Backup
function setStatusBadge(dotEl, textEl, ok, label) {
  if (dotEl) {
    dotEl.classList.toggle('ok', ok === true);
    dotEl.classList.toggle('missing', ok === false);
  }
  if (textEl) textEl.textContent = label;
}

function setInlineNote(el, text, kind = '') {
  if (!el) return;
  el.textContent = text;
  el.classList.remove('ok', 'error');
  if (kind) el.classList.add(kind);
}

function extractToolInfo(tool) {
  if (!tool) return { ok: false, label: 'Not found' };
  const ok = Boolean(tool.installed ?? tool.available ?? tool.found ?? tool.version);
  if (ok) {
    const ver = tool.version ? String(tool.version).trim() : 'Installed';
    return { ok: true, label: ver };
  }
  return { ok: false, label: tool.name === 'yt-dlp' ? 'Not installed' : 'Not found' };
}

async function refreshToolStatus() {
  if (!Desktop) {
    setStatusBadge(els.statusBackendDot, els.statusBackendText, false, 'Browser mode');
    setStatusBadge(els.statusYtdlpDot, els.statusYtdlpText, false, 'Unavailable');
    setStatusBadge(els.statusFfmpegDot, els.statusFfmpegText, false, 'Unavailable');
    return;
  }

  setStatusBadge(els.statusBackendDot, els.statusBackendText, null, 'Checking...');
  setStatusBadge(els.statusYtdlpDot, els.statusYtdlpText, null, 'Checking...');
  setStatusBadge(els.statusFfmpegDot, els.statusFfmpegText, null, 'Checking...');

  let backendOk = false;
  let backendUrl = state.backendBase || '';
  try {
    const base = await Desktop.resolveBackendBase();
    state.backendBase = base || '';
    const status = await Desktop.apiGet('/api/status');
    backendOk = Boolean(status);
    backendUrl = state.backendBase || window.location.origin;
  } catch {
    backendOk = false;
  }

  try {
    const info = await Desktop.getToolStatus();
    if (info?.backendUrl) backendUrl = info.backendUrl;
    if (els.settingsBackendUrl) {
      els.settingsBackendUrl.textContent = backendUrl ? `Backend: ${backendUrl}` : 'Same-origin backend';
    }
    setStatusBadge(
      els.statusBackendDot,
      els.statusBackendText,
      backendOk || Boolean(info?.backendUrl),
      backendOk || info?.backendUrl ? 'Running' : 'Unavailable'
    );

    const ytdlp = extractToolInfo({ name: 'yt-dlp', ...(info?.ytdlp || {}) });
    setStatusBadge(els.statusYtdlpDot, els.statusYtdlpText, ytdlp.ok, ytdlp.label);

    const ffmpeg = extractToolInfo({ name: 'ffmpeg', ...(info?.ffmpeg || {}) });
    setStatusBadge(els.statusFfmpegDot, els.statusFfmpegText, ffmpeg.ok, ffmpeg.label);

    if (els.settingsDownloadDir && !state.pendingDownloadDir) {
      const dir = info?.downloadDir || info?.download_dir || state.desktopSettings?.download_dir || state.desktopSettings?.downloadDir;
      if (dir) els.settingsDownloadDir.textContent = dir;
    }
  } catch (err) {
    setStatusBadge(els.statusBackendDot, els.statusBackendText, backendOk, backendOk ? 'Running' : 'Offline');
    setStatusBadge(els.statusYtdlpDot, els.statusYtdlpText, false, 'Check failed');
    setStatusBadge(els.statusFfmpegDot, els.statusFfmpegText, false, 'Check failed');
    setInlineNote(els.ytdlpInstallStatus, err.message || 'Could not inspect engine tools', 'error');
  }
}

async function loadSettingsIntoModal() {
  state.pendingDownloadDir = null;
  setInlineNote(els.settingsSaveStatus, '');
  if (!Desktop?.getSettings) return;
  try {
    const settingsRaw = await Desktop.getSettings();
    const settings = settingsRaw?.settings || settingsRaw || {};
    state.desktopSettings = settings;
    if (els.chkCloseToTray) {
      els.chkCloseToTray.checked = Boolean(settings?.close_to_tray ?? settings?.closeToTray ?? true);
    }
    if (els.chkAutoTranslate) {
      els.chkAutoTranslate.checked = Boolean(settings?.auto_translate ?? settings?.autoTranslate ?? true);
    }
    if (els.selectAudioQuality) {
      const q = settings?.audio_quality ?? settings?.audioQuality ?? 'best_audio';
      els.selectAudioQuality.value = ['best_audio', 'opus_high', 'best_m4a'].includes(q) ? q : 'best_audio';
    }
    if (els.selectYtdlpCookies) {
      const cb = String(settings?.ytdlp_cookies_browser ?? settings?.ytdlpCookiesBrowser ?? '').trim().toLowerCase();
      const allowed = ['', 'firefox', 'zen', 'chrome', 'chromium', 'brave', 'edge', 'opera', 'vivaldi'];
      els.selectYtdlpCookies.value = allowed.includes(cb) ? cb : '';
    }
    const dir = settings?.download_dir ?? settings?.downloadDir;
    if (els.settingsDownloadDir && dir) {
      els.settingsDownloadDir.textContent = dir;
    }
  } catch (err) {
    setInlineNote(els.settingsSaveStatus, err.message || 'Could not load settings', 'error');
  }
}

function openSettingsModal() {
  els.optionsPopover?.classList.add('hidden');
  els.settingsModal?.classList.remove('hidden');
  loadSettingsIntoModal();
  refreshToolStatus();
}

function closeSettingsModal() {
  els.settingsModal?.classList.add('hidden');
}

function buildBackupPayload() {
  const trackById = new Map(state.libraryTracks.map((t) => [t.id, t]));
  const customPlaylists = state.playlists
    .filter((p) => !p.system && !p.spotifyId?.startsWith?.('legacy:'))
    .map((p) => {
      const ids = Array.isArray(p.trackIds) ? p.trackIds : [];
      const tracks = [];
      const existingMap = new Map((Array.isArray(p.tracks) ? p.tracks : []).filter((t) => t?.id).map((t) => [t.id, t]));
      ids.forEach((id) => {
        const t = trackById.get(id) || existingMap.get(id);
        if (!t || (!t.videoId && t.source !== 'ytm' && t.source !== 'spotify')) return;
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
      });
      return {
        id: p.id,
        name: p.name,
        sourceUrl: p.sourceUrl || '',
        coverUrl: p.coverUrl || '',
        trackIds: ids,
        tracks,
      };
    });

  const favMap = new Map();
  [...state.libraryTracks, ...state.tracks].forEach((t) => {
    if (t.liked) {
      favMap.set(t.id, {
        id: t.id,
        title: t.title,
        artist: t.artist,
        album: t.album || '',
        videoId: t.videoId || '',
        source: t.source || 'local',
      });
    }
  });
  state.favoriteIds.forEach((id) => {
    if (!favMap.has(id)) favMap.set(id, { id });
  });

  const statsSnapshot = typeof StatsTracker.exportStateSnapshot === 'function'
    ? StatsTracker.exportStateSnapshot()
    : {};
  const searchHistory = typeof StatsTracker.getRecentSearches === 'function'
    ? StatsTracker.getRecentSearches()
    : [];
  const offlineMeta = state.offlineTracks.map((t) => ({
    id: t.id,
    title: t.title,
    artist: t.artist,
    album: t.album || '',
    fileExt: t.fileExt || 'm4a',
    durationSec: t.durationSec || 0,
  }));

  return {
    version: 1,
    updatedAt: new Date().toISOString(),
    playlists: customPlaylists,
    stats: statsSnapshot,
    searchHistory,
    favorites: [...favMap.values()],
    offlineMeta,
  };
}

function isStatsEmpty(snapshot) {
  if (!snapshot || typeof snapshot !== 'object') return true;
  const all = snapshot.all || {};
  const hasPlays = Number(all.plays || 0) > 0 || Number(all.seconds || 0) > 0;
  const hasSearches = Array.isArray(snapshot.searches) && snapshot.searches.length > 0;
  return !hasPlays && !hasSearches;
}

function applyBackupPayload(data, { onlyIfEmpty = false } = {}) {
  if (!data || typeof data !== 'object') return false;
  let restoredAny = false;

  const incomingPlaylists = Array.isArray(data.playlists) ? data.playlists : [];
  if (incomingPlaylists.length > 0) {
    const existingCustom = state.playlists.filter((p) => !p.system && p.id !== 'chill');
    if (!onlyIfEmpty || existingCustom.length === 0) {
      incomingPlaylists.forEach((sp) => {
        if (!sp?.id || !sp?.name) return;
        const idx = state.playlists.findIndex((p) => p.id === sp.id);
        const clean = {
          id: sp.id,
          name: sp.name,
          sourceUrl: sp.sourceUrl || '',
          coverUrl: sp.coverUrl || '',
          system: false,
          trackIds: Array.isArray(sp.trackIds) ? sp.trackIds : [],
          tracks: Array.isArray(sp.tracks) ? sp.tracks : [],
        };
        hydrateImportedPlaylistTracks(clean);
        if (idx >= 0) {
          state.playlists[idx] = { ...state.playlists[idx], ...clean };
        } else {
          state.playlists.push(clean);
        }
        restoredAny = true;
      });
      OfflineStore.saveCustomPlaylists(state.playlists, state.libraryTracks).catch(() => {});
    }
  }

  const incomingStats = data.stats;
  if (incomingStats && typeof incomingStats === 'object' && typeof StatsTracker.importStateSnapshot === 'function') {
    const currentSnap = typeof StatsTracker.exportStateSnapshot === 'function' ? StatsTracker.exportStateSnapshot() : null;
    if ((!onlyIfEmpty || isStatsEmpty(currentSnap)) && !isStatsEmpty(incomingStats)) {
      StatsTracker.importStateSnapshot(incomingStats);
      restoredAny = true;
    }
  }

  const incomingFavorites = Array.isArray(data.favorites) ? data.favorites : [];
  if (incomingFavorites.length > 0 && (!onlyIfEmpty || state.favoriteIds.size === 0)) {
    incomingFavorites.forEach((fav) => {
      const id = typeof fav === 'string' ? fav : fav?.id;
      if (id) state.favoriteIds.add(id);
    });
    [...state.libraryTracks, ...state.tracks].forEach((t) => {
      if (state.favoriteIds.has(t.id)) {
        t.liked = true;
        restoredAny = true;
      }
    });
    const cur = getCurrentTrack();
    if (cur) {
      els.btnLike.classList.toggle('liked', Boolean(cur.liked));
      els.btnLike.setAttribute('aria-pressed', String(Boolean(cur.liked)));
    }
  }

  if (restoredAny) {
    renderLibrary();
    renderStatsView();
  }
  return restoredAny;
}

let autoBackupTimer = null;
function scheduleAutoBackup() {
  if (!Desktop?.isTauri?.() || !Desktop?.saveAppState) return;
  clearTimeout(autoBackupTimer);
  autoBackupTimer = setTimeout(() => {
    saveBackupToDisk(true).catch(() => {});
  }, 2500);
}

async function saveBackupToDisk(silent = false) {
  if (!Desktop?.saveAppState) {
    if (!silent) {
      setInlineNote(els.backupStatus, 'Backend unavailable', 'error');
      showToast('Backup requires the desktop backend.', 'error');
    }
    return;
  }
  try {
    await Desktop.saveAppState(buildBackupPayload());
    if (!silent) {
      setInlineNote(els.backupStatus, 'Backup saved to state.json', 'ok');
      showToast('Backup saved to disk', 'success');
    }
  } catch (err) {
    if (!silent) {
      setInlineNote(els.backupStatus, err.message || 'Backup failed', 'error');
      showToast(`Backup failed: ${err.message || err}`, 'error');
    }
  }
}

async function restoreBackupFromDisk() {
  if (!Desktop?.loadAppState) {
    setInlineNote(els.backupStatus, 'Backend unavailable', 'error');
    showToast('Restore requires the desktop backend.', 'error');
    return;
  }
  try {
    const dataRaw = await Desktop.loadAppState();
    const data = dataRaw?.state || dataRaw;
    const ok = applyBackupPayload(data, { onlyIfEmpty: false });
    if (ok) {
      setInlineNote(els.backupStatus, 'Backup restored from disk', 'ok');
      showToast('Restored playlists, stats & favorites', 'success');
    } else {
      setInlineNote(els.backupStatus, 'No saved data found in state.json');
      showToast('No backup data found to restore', 'info');
    }
  } catch (err) {
    setInlineNote(els.backupStatus, err.message || 'Restore failed', 'error');
    showToast(`Restore failed: ${err.message || err}`, 'error');
  }
}

els.btnSettings?.addEventListener('click', openSettingsModal);
els.btnCloseSettingsModal?.addEventListener('click', closeSettingsModal);
els.settingsModal?.addEventListener('click', (e) => {
  if (e.target === els.settingsModal) closeSettingsModal();
});
els.btnRefreshTools?.addEventListener('click', refreshToolStatus);

els.btnInstallYtdlp?.addEventListener('click', async () => {
  if (!Desktop?.installYtdlp) return;
  els.btnInstallYtdlp.disabled = true;
  els.ytdlpSpinner?.classList.remove('hidden');
  if (els.ytdlpBtnLabel) els.ytdlpBtnLabel.textContent = 'Installing...';
  setInlineNote(els.ytdlpInstallStatus, 'Downloading latest yt-dlp binary...');
  try {
    const res = await Desktop.installYtdlp();
    const ytdlpObj = res?.ytdlp || res;
    const ver = ytdlpObj?.version ? ` (${ytdlpObj.version})` : '';
    setInlineNote(els.ytdlpInstallStatus, `yt-dlp ready${ver}`, 'ok');
    showToast(`yt-dlp installed${ver}`, 'success');
    await refreshToolStatus();
  } catch (err) {
    setInlineNote(els.ytdlpInstallStatus, err.message || 'Install failed', 'error');
    showToast(`yt-dlp install failed: ${err.message || err}`, 'error');
  } finally {
    els.btnInstallYtdlp.disabled = false;
    els.ytdlpSpinner?.classList.add('hidden');
    if (els.ytdlpBtnLabel) els.ytdlpBtnLabel.textContent = 'Install / Update yt-dlp';
  }
});

els.btnChooseDownloadDir?.addEventListener('click', async () => {
  if (!Desktop?.pickDownloadDir) return;
  try {
    const dir = await Desktop.pickDownloadDir();
    if (dir) {
      state.pendingDownloadDir = dir;
      if (els.settingsDownloadDir) els.settingsDownloadDir.textContent = dir;
      setInlineNote(els.settingsSaveStatus, 'Folder selected — click Save Settings to apply');
    }
  } catch (err) {
    showToast(`Folder picker failed: ${err.message || err}`, 'error');
  }
});

els.btnOpenDownloads?.addEventListener('click', async () => {
  if (!Desktop?.openDownloadsDir) return;
  try {
    const opened = await Desktop.openDownloadsDir();
    if (opened === false) {
      showToast('Opening folders requires the desktop app.', 'info');
    }
  } catch (err) {
    showToast(`Cannot open downloads: ${err.message || err}`, 'error');
  }
});

els.btnOpenDataDir?.addEventListener('click', async () => {
  if (!Desktop?.openDataDir) return;
  try {
    const opened = await Desktop.openDataDir();
    if (opened === false) {
      showToast('Opening folders requires the desktop app.', 'info');
    }
  } catch (err) {
    showToast(`Cannot open app data folder: ${err.message || err}`, 'error');
  }
});

els.btnSaveSettings?.addEventListener('click', async () => {
  if (!Desktop?.saveSettings) return;
  const current = state.desktopSettings || {};
  const closeToTray = Boolean(els.chkCloseToTray?.checked);
  const autoTranslate = Boolean(els.chkAutoTranslate?.checked);
  const audioQuality = els.selectAudioQuality?.value || 'best_audio';
  const ytdlpCookiesBrowser = els.selectYtdlpCookies?.value || null;
  const downloadDir = state.pendingDownloadDir ?? (current.downloadDir ?? current.download_dir ?? null);

  const payload = {
    downloadDir,
    preferredPort: Number(current.preferredPort ?? current.preferred_port ?? 48124),
    audioQuality,
    closeToTray,
    country: current.country || 'ZZ',
    autoTranslate,
    cacheLimitMb: Number(current.cacheLimitMb ?? current.cache_limit_mb ?? 2048),
    ytdlpCookiesBrowser,
  };

  try {
    const saved = await Desktop.saveSettings(payload);
    state.desktopSettings = saved?.settings || saved || payload;
    state.pendingDownloadDir = null;
    state.showTranslation = autoTranslate;
    els.btnTranslate?.classList.toggle('active', autoTranslate);
    els.lyricsList?.classList.toggle('hide-translation', !autoTranslate);
    setInlineNote(els.settingsSaveStatus, 'Settings saved', 'ok');
    showToast('Desktop settings saved', 'success');
  } catch (err) {
    setInlineNote(els.settingsSaveStatus, err.message || 'Failed to save settings', 'error');
    showToast(`Save failed: ${err.message || err}`, 'error');
  }
});

els.btnSaveBackup?.addEventListener('click', () => saveBackupToDisk(false));
els.btnRestoreBackup?.addEventListener('click', restoreBackupFromDisk);

// Boot
async function boot() {
  updateNetworkBadge();
  Desktop?.setToastHandler?.(showToast);
  Desktop?.onMediaAction?.(handleMediaAction);

  if (Desktop?.resolveBackendBase) {
    try {
      state.backendBase = (await Desktop.resolveBackendBase()) || '';
      if (els.settingsBackendUrl) {
        els.settingsBackendUrl.textContent = state.backendBase
          ? `Backend: ${state.backendBase}`
          : 'Same-origin backend';
      }
    } catch {
      state.backendBase = '';
    }
  }

  await refreshOfflineLibrary();
  let savedPlaylists = [];
  try {
    savedPlaylists = await OfflineStore.loadCustomPlaylists();
    savedPlaylists.forEach((sp) => {
      hydrateImportedPlaylistTracks(sp);
      if (!state.playlists.some((p) => p.id === sp.id)) {
        state.playlists.push({ ...sp, system: false });
      }
    });
  } catch {
    // Ignore storage load errors
  }

  // Gentle first-run restore from Rust state.json when localStorage/IndexedDB are fresh
  if (Desktop?.isTauri?.() && Desktop?.loadAppState) {
    const currentStats = typeof StatsTracker.exportStateSnapshot === 'function'
      ? StatsTracker.exportStateSnapshot()
      : null;
    if (savedPlaylists.length === 0 && isStatsEmpty(currentStats)) {
      try {
        const backupRaw = await Desktop.loadAppState();
        const backup = backupRaw?.state || backupRaw;
        applyBackupPayload(backup, { onlyIfEmpty: true });
      } catch {
        // Ignore first-run restore errors
      }
    }
  }

  if (state.tracks.length > 0) {
    loadTrack(0, false);
  } else {
    renderLibrary();
  }

  preloadYtmCharts();
  scheduleTick(true);

  // Warm the first playable saved-playlist track silently so hitting Play feels instant.
  if (navigator.onLine !== false) {
    setTimeout(() => {
      const custom = state.playlists.find((p) => !p.system && Array.isArray(p.trackIds) && p.trackIds.length > 0);
      if (!custom) return;
      const firstPlayable = custom.trackIds
        .map((id) => state.libraryTracks.find((t) => t.id === id))
        .find((t) => t && t.source === 'ytm' && t.videoId && !t.audioUrl);
      if (firstPlayable && state._lastPreloadedVid !== firstPlayable.videoId) {
        state._lastPreloadedVid = firstPlayable.videoId;
        SimpMusic.preloadYtmStream(firstPlayable.videoId);
      }
    }, 500);
  }
}

boot();
})();
