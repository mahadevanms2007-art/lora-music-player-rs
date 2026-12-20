(() => {
'use strict';

// Encodes mono/stereo Float32 PCM into a playable WAV Blob URL so Web Audio AnalyserNode works cleanly.
function createWavBlobUrl(durationSec, renderSample) {
  const sampleRate = 22050;
  const numSamples = Math.floor(durationSec * sampleRate);
  const buffer = new ArrayBuffer(44 + numSamples * 4);
  const view = new DataView(buffer);

  const writeStr = (offset, str) => {
    for (let i = 0; i < str.length; i++) {
      view.setUint8(offset + i, str.charCodeAt(i));
    }
  };

  writeStr(0, 'RIFF');
  view.setUint32(4, 36 + numSamples * 4, true);
  writeStr(8, 'WAVE');
  writeStr(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 2, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 4, true);
  view.setUint16(32, 4, true);
  view.setUint16(34, 16, true);
  writeStr(36, 'data');
  view.setUint32(40, numSamples * 4, true);

  let offset = 44;
  for (let i = 0; i < numSamples; i++) {
    const t = i / sampleRate;
    const [l, r] = renderSample(t, durationSec);
    const cl = Math.max(-1, Math.min(1, l));
    const cr = Math.max(-1, Math.min(1, r));
    view.setInt16(offset, cl * 32767, true);
    view.setInt16(offset + 2, cr * 32767, true);
    offset += 4;
  }

  const blob = new Blob([buffer], { type: 'audio/wav' });
  return URL.createObjectURL(blob);
}

function synthTrack(bpm, chords, melodyFreqs, bassFreqs, durationSec) {
  const beatSec = 60 / bpm;
  return createWavBlobUrl(durationSec, (t, dur) => {
    const fadeIn = Math.min(1, t / 0.8);
    const fadeOut = Math.min(1, (dur - t) / 1.4);
    const masterEnv = fadeIn * fadeOut;

    const beatIdx = Math.floor(t / beatSec);
    const beatFrac = (t % beatSec) / beatSec;
    const barIdx = Math.floor(beatIdx / 4) % chords.length;

    // Punchy kick on 1 and 3, soft clap/hat pulse for visualizer dynamics
    let kick = 0;
    if (beatIdx % 2 === 0 && beatFrac < 0.35) {
      const kEnv = Math.exp(-beatFrac * 15);
      kick = Math.sin(2 * Math.PI * (46 + 90 * Math.exp(-beatFrac * 22)) * (beatFrac * beatSec)) * kEnv * 0.44;
    }

    // Crisp hi-hat offbeat
    const eighthFrac = ((t * 2) % beatSec) / beatSec;
    const hatEnv = Math.exp(-eighthFrac * 26);
    const noise = Math.sin(t * 14321.7) * Math.cos(t * 9431.3);
    const hat = noise * hatEnv * 0.08;

    // Warm electric piano chord pad
    const chord = chords[barIdx];
    let padL = 0;
    let padR = 0;
    for (let c = 0; c < chord.length; c++) {
      const f = chord[c];
      const wobble = 1 + 0.002 * Math.sin(t * 2.5 + c);
      const s = Math.sin(2 * Math.PI * f * wobble * t) * 0.08 + Math.sin(2 * Math.PI * f * 2 * t) * 0.02;
      padL += s * (c % 2 === 0 ? 1.1 : 0.7);
      padR += s * (c % 2 === 0 ? 0.7 : 1.1);
    }

    // Bass groove
    const bf = bassFreqs[barIdx];
    const bassEnv = 0.65 + 0.35 * Math.exp(-beatFrac * 6);
    const bass =
      (Math.sin(2 * Math.PI * bf * t) * 0.24 + Math.sin(2 * Math.PI * bf * 2 * t) * 0.07) * bassEnv;

    // Lead bell / synth phrase
    const mIdx = Math.floor(t / (beatSec / 2)) % melodyFreqs.length;
    const mf = melodyFreqs[mIdx];
    const mFrac = (t % (beatSec / 2)) / (beatSec / 2);
    const mEnv = mf > 0 ? Math.exp(-mFrac * 4.5) : 0;
    const lead = mf > 0 ? Math.sin(2 * Math.PI * mf * t) * mEnv * 0.16 : 0;

    const l = (kick + hat + padL + bass + lead * 1.05) * masterEnv;
    const r = (kick + hat + padR + bass + lead * 0.95) * masterEnv;
    return [l, r];
  });
}

function buildDemoTracks() {
  const { generateProceduralCover, parseLrc } = window.Aura;
  const track1Lrc = `
[00:00.50]Whenever our eyes meet
[00:00.50]我们目光交汇时
[00:04.20]You know you leave me in a trance
[00:04.20]你知道，你让我恍惚
[00:08.00]It means everything to me
[00:08.00]对我而言，这就是一切
[00:11.80]Looking down below
[00:11.80]俯瞰风景
[00:15.40]The one I seek to find
[00:15.40]我寻觅的那个人
[00:19.10]No matter where you might go
[00:19.10]无论你将去往何方
[00:22.80]Remember you'll be on my mind
[00:22.80]记住，你永在我心
[00:26.50](HEY) Always watching over me somehow you
[00:26.50]（嘿）无论如何总会守护着我
[00:30.20]Carrying me through the dark hour
[00:30.20]带我穿过那段漆黑时刻
[00:34.00]Full moon rises above the midnight sky
[00:34.00]满月升起在午夜天际之上
`.trim();

  const track2Lrc = `
[00:00.50]Neon reflections along the wet avenue
[00:00.50]霓虹倒映在微湿的长街
[00:04.50]Radio humming a slow crimson frequency
[00:04.50]电台低吟着绯红的频率
[00:08.60]Hold onto the stillness before the signal fades
[00:08.60]在信号消散前留住此刻寂静
[00:12.80]Footsteps echoing past the midnight station
[00:12.80]脚步声回荡在午夜车站之外
[00:17.00]Every color shifts with the turning dial
[00:17.00]每一道色彩随指针缓缓流转
[00:21.20]Keep the tape spinning till the morning light
[00:21.20]让磁带一直旋转到晨光微亮
[00:25.60]Drifting through velvet horizon skies
[00:25.60]穿梭于丝绒般的天际线
`.trim();

  const track3Lrc = `
[00:00.50]Raindrops tracing lines across glass
[00:00.50]雨滴在玻璃上勾勒出轨迹
[00:04.40]Emerald glow beneath the quiet canopy
[00:04.40]静谧林冠下泛起翡翠微光
[00:08.40]Breathing in the cool midnight air
[00:08.40]呼吸着清冽的午夜空气
[00:12.50]Frequencies rippling like water on stone
[00:12.50]声波如石上流水般荡漾
[00:16.80]Every pulse answers the beating rhythm
[00:16.80]每一次脉动回应着节拍韵律
[00:21.00]Stay in the stillness of phosphor rain
[00:21.00]停留在磷光微雨的宁静之中
`.trim();

  return [
    {
      id: 'demo-1',
      title: 'Color Your Night',
      artist: 'Lotus Juice, Azumi Takahashi',
      album: 'Reload Midnight Session',
      coverUrl: generateProceduralCover('Color Your Night', 'Lotus Juice, Azumi Takahashi', {
        c1: '#0a1f3d',
        c2: '#154d8a',
        c3: '#0b2242',
        accent: '#4cc3ff',
        badge: 'P3R',
      }),
      durationSec: 38,
      audioUrl: '',
      buildAudio: () => synthTrack(
        112,
        [
          [220, 261.63, 329.63, 392.0],
          [196, 246.94, 293.66, 369.99],
          [174.61, 220, 261.63, 329.63],
          [164.81, 196, 246.94, 329.63],
        ],
        [659.25, 0, 587.33, 523.25, 493.88, 0, 523.25, 659.25, 783.99, 0, 659.25, 587.33, 523.25, 440, 392, 0],
        [110, 98, 87.31, 82.41],
        38
      ),
      lyrics: parseLrc(track1Lrc),
      liked: true,
    },
    {
      id: 'demo-2',
      title: 'Velvet Horizon',
      artist: 'Midnight Circuit',
      album: 'Afterglow FM',
      coverUrl: generateProceduralCover('Velvet Horizon', 'Midnight Circuit', {
        c1: '#2a0918',
        c2: '#7a1939',
        c3: '#1f0b1d',
        accent: '#ff6384',
        badge: 'FM',
      }),
      durationSec: 30,
      audioUrl: '',
      buildAudio: () => synthTrack(
        96,
        [
          [196, 246.94, 293.66, 392],
          [220, 261.63, 329.63, 440],
          [174.61, 220, 261.63, 349.23],
          [146.83, 196, 246.94, 329.63],
        ],
        [587.33, 523.25, 0, 493.88, 523.25, 0, 659.25, 587.33, 440, 0, 493.88, 523.25, 440, 392, 349.23, 0],
        [98, 110, 87.31, 73.42],
        30
      ),
      lyrics: parseLrc(track2Lrc),
      liked: false,
    },
    {
      id: 'demo-3',
      title: 'Phosphor Rain',
      artist: 'Kaito & Sola',
      album: 'Nocturne Garden',
      coverUrl: generateProceduralCover('Phosphor Rain', 'Kaito & Sola', {
        c1: '#06211e',
        c2: '#0f594f',
        c3: '#072a2c',
        accent: '#3ee8b5',
        badge: 'ARC',
      }),
      durationSec: 26,
      audioUrl: '',
      buildAudio: () => synthTrack(
        104,
        [
          [164.81, 207.65, 246.94, 329.63],
          [185.0, 220.0, 277.18, 369.99],
          [146.83, 185.0, 220.0, 293.66],
          [164.81, 196.0, 246.94, 329.63],
        ],
        [493.88, 0, 554.37, 659.25, 587.33, 0, 554.37, 493.88, 440, 0, 493.88, 554.37, 493.88, 440, 369.99, 0],
        [82.41, 92.5, 73.42, 82.41],
        26
      ),
      lyrics: parseLrc(track3Lrc),
      liked: false,
    },
  ];
}

window.Aura = window.Aura || {};
window.Aura.buildDemoTracks = buildDemoTracks;
})();
