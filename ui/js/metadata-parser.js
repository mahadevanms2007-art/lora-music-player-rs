(() => {
'use strict';

// Binary metadata (ID3v2, FLAC, M4A) + LRC synchronized lyric parser.

const TEXT_DECODERS = {
  latin1: new TextDecoder('iso-8859-1'),
  utf8: new TextDecoder('utf-8'),
  utf16le: new TextDecoder('utf-16le'),
  utf16be: new TextDecoder('utf-16be'),
};

function decodeId3String(bytes, encodingByte) {
  if (!bytes || bytes.length === 0) return '';
  if (encodingByte === 0) {
    return TEXT_DECODERS.latin1.decode(bytes).replace(/\0+$/, '');
  }
  if (encodingByte === 3) {
    return TEXT_DECODERS.utf8.decode(bytes).replace(/\0+$/, '');
  }
  if (encodingByte === 2) {
    return TEXT_DECODERS.utf16be.decode(bytes).replace(/\0+$/, '');
  }
  if (encodingByte === 1) {
    if (bytes.length >= 2) {
      if (bytes[0] === 0xff && bytes[1] === 0xfe) {
        return TEXT_DECODERS.utf16le.decode(bytes.subarray(2)).replace(/\0+$/, '');
      }
      if (bytes[0] === 0xfe && bytes[1] === 0xff) {
        return TEXT_DECODERS.utf16be.decode(bytes.subarray(2)).replace(/\0+$/, '');
      }
    }
    return TEXT_DECODERS.utf16le.decode(bytes).replace(/\0+$/, '');
  }
  return TEXT_DECODERS.utf8.decode(bytes).replace(/\0+$/, '');
}

function findNullTerminator(bytes, start, isUtf16) {
  if (isUtf16) {
    for (let i = start; i + 1 < bytes.length; i += 2) {
      if (bytes[i] === 0 && bytes[i + 1] === 0) return i;
    }
    return bytes.length;
  }
  for (let i = start; i < bytes.length; i++) {
    if (bytes[i] === 0) return i;
  }
  return bytes.length;
}

function syncsafeToInt(b0, b1, b2, b3) {
  return ((b0 & 0x7f) << 21) | ((b1 & 0x7f) << 14) | ((b2 & 0x7f) << 7) | (b3 & 0x7f);
}

function uint32BE(bytes, offset) {
  return (
    ((bytes[offset] << 24) >>> 0) |
    (bytes[offset + 1] << 16) |
    (bytes[offset + 2] << 8) |
    bytes[offset + 3]
  );
}

function uint32LE(bytes, offset) {
  return (
    (bytes[offset]) |
    (bytes[offset + 1] << 8) |
    (bytes[offset + 2] << 16) |
    ((bytes[offset + 3] << 24) >>> 0)
  );
}

function parseId3v2(bytes) {
  if (bytes.length < 10 || bytes[0] !== 0x49 || bytes[1] !== 0x44 || bytes[2] !== 0x33) {
    return null;
  }
  const major = bytes[3];
  const flags = bytes[5];
  const tagSize = syncsafeToInt(bytes[6], bytes[7], bytes[8], bytes[9]);
  const end = Math.min(bytes.length, 10 + tagSize);

  let pos = 10;
  if ((flags & 0x40) !== 0 && pos + 4 <= end) {
    const extSize = major === 4 ? syncsafeToInt(bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]) : uint32BE(bytes, pos);
    pos += extSize;
  }

  const result = { title: '', artist: '', album: '', genre: '', coverUrl: null, lyricsText: '' };

  while (pos + 10 <= end) {
    const id = TEXT_DECODERS.latin1.decode(bytes.subarray(pos, pos + 4));
    if (!/^[A-Z0-9]{4}$/.test(id)) break;

    const frameSize =
      major === 4
        ? syncsafeToInt(bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7])
        : uint32BE(bytes, pos + 4);
    pos += 10;

    if (frameSize <= 0 || pos + frameSize > end) break;
    const payload = bytes.subarray(pos, pos + frameSize);
    pos += frameSize;

    if (id === 'TIT2') {
      result.title = decodeId3String(payload.subarray(1), payload[0]).trim();
    } else if (id === 'TPE1') {
      result.artist = decodeId3String(payload.subarray(1), payload[0]).trim();
    } else if (id === 'TALB') {
      result.album = decodeId3String(payload.subarray(1), payload[0]).trim();
    } else if (id === 'TCON') {
      result.genre = decodeId3String(payload.subarray(1), payload[0]).replace(/^\(\d+\)/, '').trim();
    } else if (id === 'USLT' && payload.length > 4) {
      const enc = payload[0];
      const isUtf16 = enc === 1 || enc === 2;
      const descEnd = findNullTerminator(payload, 4, isUtf16);
      const textStart = descEnd + (isUtf16 ? 2 : 1);
      if (textStart < payload.length) {
        result.lyricsText = decodeId3String(payload.subarray(textStart), enc);
      }
    } else if (id === 'APIC' && payload.length > 4 && !result.coverUrl) {
      const enc = payload[0];
      const mimeEnd = findNullTerminator(payload, 1, false);
      const mime = TEXT_DECODERS.latin1.decode(payload.subarray(1, mimeEnd)) || 'image/jpeg';
      const picTypeIdx = mimeEnd + 1;
      const isUtf16 = enc === 1 || enc === 2;
      const descEnd = findNullTerminator(payload, picTypeIdx + 1, isUtf16);
      const imgStart = descEnd + (isUtf16 ? 2 : 1);
      if (imgStart < payload.length) {
        const blob = new Blob([payload.subarray(imgStart)], { type: mime });
        result.coverUrl = URL.createObjectURL(blob);
      }
    }
  }

  return result;
}

function parseFlac(bytes) {
  if (
    bytes.length < 8 ||
    bytes[0] !== 0x66 ||
    bytes[1] !== 0x4c ||
    bytes[2] !== 0x61 ||
    bytes[3] !== 0x43
  ) {
    return null;
  }

  const result = { title: '', artist: '', album: '', genre: '', coverUrl: null, lyricsText: '' };
  let pos = 4;

  while (pos + 4 <= bytes.length) {
    const header = bytes[pos];
    const isLast = (header & 0x80) !== 0;
    const blockType = header & 0x7f;
    const length = (bytes[pos + 1] << 16) | (bytes[pos + 2] << 8) | bytes[pos + 3];
    pos += 4;
    if (pos + length > bytes.length) break;

    const block = bytes.subarray(pos, pos + length);
    pos += length;

    if (blockType === 4 && block.length >= 8) {
      // VORBIS_COMMENT
      let vp = 0;
      const vendorLen = uint32LE(block, vp);
      vp += 4 + vendorLen;
      if (vp + 4 <= block.length) {
        const count = uint32LE(block, vp);
        vp += 4;
        for (let i = 0; i < count && vp + 4 <= block.length; i++) {
          const len = uint32LE(block, vp);
          vp += 4;
          if (vp + len > block.length) break;
          const comment = TEXT_DECODERS.utf8.decode(block.subarray(vp, vp + len));
          vp += len;
          const eq = comment.indexOf('=');
          if (eq !== -1) {
            const key = comment.slice(0, eq).toUpperCase();
            const val = comment.slice(eq + 1).trim();
            if (key === 'TITLE' && !result.title) result.title = val;
            if (key === 'ARTIST' && !result.artist) result.artist = val;
            if (key === 'ALBUM' && !result.album) result.album = val;
            if (key === 'GENRE' && !result.genre) result.genre = val;
            if ((key === 'LYRICS' || key === 'UNSYNCEDLYRICS') && !result.lyricsText) {
              result.lyricsText = val;
            }
          }
        }
      }
    } else if (blockType === 6 && block.length > 32 && !result.coverUrl) {
      // PICTURE
      let pp = 4;
      const mimeLen = uint32BE(block, pp);
      pp += 4;
      const mime = TEXT_DECODERS.latin1.decode(block.subarray(pp, pp + mimeLen)) || 'image/jpeg';
      pp += mimeLen;
      const descLen = uint32BE(block, pp);
      pp += 4 + descLen + 16; // width, height, depth, colors
      if (pp + 4 <= block.length) {
        const picLen = uint32BE(block, pp);
        pp += 4;
        if (pp + picLen <= block.length) {
          const blob = new Blob([block.subarray(pp, pp + picLen)], { type: mime });
          result.coverUrl = URL.createObjectURL(blob);
        }
      }
    }

    if (isLast) break;
  }

  return result;
}

function parseMp4Atoms(bytes, start, end, result) {
  let pos = start;
  const containers = new Set(['moov', 'udta', 'meta', 'ilst']);
  while (pos + 8 <= end) {
    let size = uint32BE(bytes, pos);
    const type = TEXT_DECODERS.latin1.decode(bytes.subarray(pos + 4, pos + 8));
    if (size < 8 || pos + size > end) break;

    if (containers.has(type)) {
      const childStart = type === 'meta' ? pos + 12 : pos + 8;
      parseMp4Atoms(bytes, childStart, pos + size, result);
    } else if (type === '\xa9nam' || type === '\xa9ART' || type === '\xa9alb' || type === '\xa9gen' || type === '\xa9lyr' || type === 'covr') {
      // Look for nested 'data' atom
      let dp = pos + 8;
      while (dp + 16 <= pos + size) {
        const dSize = uint32BE(bytes, dp);
        const dType = TEXT_DECODERS.latin1.decode(bytes.subarray(dp + 4, dp + 8));
        if (dSize < 16 || dp + dSize > pos + size) break;
        if (dType === 'data') {
          const flag = uint32BE(bytes, dp + 8);
          const dataBytes = bytes.subarray(dp + 16, dp + dSize);
          if (type === 'covr' && !result.coverUrl) {
            const mime = flag === 14 ? 'image/png' : 'image/jpeg';
            result.coverUrl = URL.createObjectURL(new Blob([dataBytes], { type: mime }));
          } else if (flag === 1) {
            const text = TEXT_DECODERS.utf8.decode(dataBytes).trim();
            if (type === '\xa9nam') result.title = text;
            if (type === '\xa9ART') result.artist = text;
            if (type === '\xa9alb') result.album = text;
            if (type === '\xa9gen') result.genre = text;
            if (type === '\xa9lyr') result.lyricsText = text;
          }
        }
        dp += dSize;
      }
    }
    pos += size;
  }
}

function parseMp4(bytes) {
  if (bytes.length < 12) return null;
  const box = TEXT_DECODERS.latin1.decode(bytes.subarray(4, 8));
  if (box !== 'ftyp') return null;
  const result = { title: '', artist: '', album: '', genre: '', coverUrl: null, lyricsText: '' };
  parseMp4Atoms(bytes, 0, bytes.length, result);
  return result;
}

async function parseAudioMetadata(file) {
  const fallbackTitle = file.name.replace(/\.[^/.]+$/, '');
  const sliceSize = Math.min(file.size, 6 * 1024 * 1024);
  const buffer = await file.slice(0, sliceSize).arrayBuffer();
  const bytes = new Uint8Array(buffer);

  let parsed = parseId3v2(bytes) || parseFlac(bytes) || parseMp4(bytes);
  if (!parsed) {
    parsed = { title: '', artist: '', album: '', genre: '', coverUrl: null, lyricsText: '' };
  }

  return {
    title: parsed.title || fallbackTitle,
    artist: parsed.artist || 'Local Audio',
    album: parsed.album || '',
    genre: parsed.genre || '',
    coverUrl: parsed.coverUrl,
    lyrics: parsed.lyricsText ? parseLrc(parsed.lyricsText) : [],
  };
}

function parseLrc(text) {
  if (!text || typeof text !== 'string') return [];

  let offsetSec = 0;
  const offsetMatch = text.match(/\[offset:\s*([+-]?\d+)\]/i);
  if (offsetMatch) {
    offsetSec = parseInt(offsetMatch[1], 10) / 1000;
  }

  const rawEntries = [];
  const timeTagRegex = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
  const lines = text.split(/\r?\n/);

  for (const line of lines) {
    const tags = [];
    let match;
    timeTagRegex.lastIndex = 0;
    while ((match = timeTagRegex.exec(line)) !== null) {
      const mins = parseInt(match[1], 10);
      const secs = parseInt(match[2], 10);
      const msRaw = match[3] || '0';
      const ms = msRaw.length === 1 ? parseInt(msRaw, 10) * 100 : msRaw.length === 2 ? parseInt(msRaw, 10) * 10 : parseInt(msRaw, 10);
      const time = Math.max(0, mins * 60 + secs + ms / 1000 - offsetSec);
      tags.push(time);
    }

    const content = line.replace(timeTagRegex, '').trim();
    if (tags.length > 0 && content) {
      for (const t of tags) {
        rawEntries.push({ time: t, text: content });
      }
    }
  }

  // Fallback for unsynced plain lyrics
  if (rawEntries.length === 0) {
    return lines
      .map((l) => l.trim())
      .filter((l) => l && !/^\[[a-z]+:.*\]$/i.test(l))
      .map((l, idx) => ({ time: idx * 3.5, primary: l, secondary: '' }));
  }

  rawEntries.sort((a, b) => a.time - b.time);

  // Merge dual-language lines sharing essentially the same timestamp (NetEase bilingual style)
  const merged = [];
  for (const entry of rawEntries) {
    const prev = merged[merged.length - 1];
    if (prev && Math.abs(prev.time - entry.time) < 0.08 && !prev.secondary) {
      prev.secondary = entry.text;
    } else {
      merged.push({ time: entry.time, primary: entry.text, secondary: '' });
    }
  }

  return merged;
}

function generateProceduralCover(title, artist, theme) {
  const size = 640;
  const canvas = document.createElement('canvas');
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext('2d');

  // Background gradient
  const grad = ctx.createLinearGradient(0, 0, size, size);
  grad.addColorStop(0, theme.c1);
  grad.addColorStop(0.55, theme.c2);
  grad.addColorStop(1, theme.c3);
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, size, size);

  // Diagonal editorial typography band + geometric motif
  ctx.save();
  ctx.globalAlpha = 0.16;
  ctx.fillStyle = '#ffffff';
  for (let i = 0; i < 6; i++) {
    ctx.beginPath();
    ctx.arc(size * 0.72, size * 0.34, Math.max(12, 90 + i * 48), 0, Math.PI * 2);
    ctx.lineWidth = 2;
    ctx.strokeStyle = '#ffffff';
    ctx.stroke();
  }
  ctx.restore();

  ctx.save();
  ctx.fillStyle = theme.accent;
  ctx.beginPath();
  ctx.arc(size * 0.72, size * 0.34, 130, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = 'rgba(255,255,255,0.92)';
  ctx.beginPath();
  ctx.moveTo(0, size * 0.65);
  ctx.lineTo(size * 0.68, 0);
  ctx.lineTo(size * 0.9, 0);
  ctx.lineTo(size * 0.22, size * 0.65);
  ctx.closePath();
  ctx.globalAlpha = 0.18;
  ctx.fill();
  ctx.restore();

  // Crisp silhouette / emblem
  ctx.save();
  ctx.fillStyle = '#09121e';
  ctx.beginPath();
  ctx.arc(size * 0.5, size * 0.48, 128, 0, Math.PI * 2);
  ctx.fill();

  ctx.strokeStyle = theme.accent;
  ctx.lineWidth = 6;
  ctx.beginPath();
  ctx.arc(size * 0.5, size * 0.48, 144, -0.4, Math.PI * 1.15);
  ctx.stroke();

  ctx.fillStyle = '#ffffff';
  ctx.font = '700 44px "Segoe UI", sans-serif';
  ctx.textAlign = 'center';
  ctx.fillText(theme.badge, size * 0.5, size * 0.50);

  ctx.font = '600 22px "Segoe UI", sans-serif';
  ctx.fillStyle = 'rgba(255,255,255,0.78)';
  ctx.fillText(title.toUpperCase().slice(0, 22), size * 0.5, size * 0.84);
  ctx.font = '500 16px "Segoe UI", sans-serif';
  ctx.fillStyle = 'rgba(255,255,255,0.58)';
  ctx.fillText(artist.slice(0, 28), size * 0.5, size * 0.89);
  ctx.restore();

  return canvas.toDataURL('image/png');
}

window.Aura = window.Aura || {};
window.Aura.parseAudioMetadata = parseAudioMetadata;
window.Aura.parseLrc = parseLrc;
window.Aura.generateProceduralCover = generateProceduralCover;
})();
