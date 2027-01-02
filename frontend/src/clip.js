const stops = new WeakMap();

export function playClip(player, start, end) {
  stops.get(player)?.();
  const clear = () => {
    player.removeEventListener("timeupdate", check);
    player.removeEventListener("pause", clear);
    stops.delete(player);
  };
  function check() {
    if (player.currentTime >= end / 1000) {
      player.pause();
      clear();
    }
  }
  player.currentTime = start / 1000;
  stops.set(player, clear);
  player.addEventListener("timeupdate", check);
  player.addEventListener("pause", clear);
  player.play().catch(clear);
}

// Decode the local preview blob only. Downsample before measuring the energy
// in each bar and keep native controls for unknown/long or unsupported audio.
export async function waveform(player) {
  const url = player.src;
  if (!url.startsWith("blob:" + location.origin + "/") ||
      !(player.duration > 0 && player.duration <= 600)) return new Uint8Array();
  const context = new OfflineAudioContext(1, 1, 8000);
  const data = await context.decodeAudioData(await (await fetch(url)).arrayBuffer());
  const samples = data.getChannelData(0);
  const levels = Array.from({ length: 74 }, (_, i) => {
    const start = Math.floor(samples.length * i / 74);
    const end = Math.floor(samples.length * (i + 1) / 74);
    let sum = 0;
    for (let j = start; j < end; j++) sum += samples[j] ** 2;
    return Math.sqrt(sum / Math.max(1, end - start));
  });
  const max = Math.max(0.0001, ...levels);
  return Uint8Array.from(levels, value => 4 + 34 * Math.sqrt(value / max));
}

function encode(samples) {
  const wav = new ArrayBuffer(44 + samples.length * 2);
  const view = new DataView(wav);
  for (const [offset, tag] of [[0, "RIFF"], [8, "WAVEfmt "], [36, "data"]]) {
    for (let i = 0; i < tag.length; i++) view.setUint8(offset + i, tag.charCodeAt(i));
  }
  for (const [offset, value] of [[4, wav.byteLength - 8], [16, 16], [24, 16000],
    [28, 32000], [40, samples.length * 2]]) view.setUint32(offset, value, true);
  for (const [offset, value] of [[20, 1], [22, 1], [32, 2], [34, 16]]) {
    view.setUint16(offset, value, true);
  }
  samples.forEach((v, i) => view.setInt16(44 + i * 2,
    Math.max(-32768, Math.min(32767, Math.round(v * 32768))), true));
  return wav;
}

export async function localPauses(player, start, end) {
  const url = player.src;
  if (!url.startsWith("blob:" + location.origin + "/") || !(player.duration <= 1200) ||
      !(start >= 0 && end <= player.duration * 1000 && end - start >= 1000 && end - start <= 180000)) {
    throw new Error("Invalid selection");
  }
  const file = await (await fetch(url)).arrayBuffer();
  const context = new OfflineAudioContext(1, (end - start) * 16, 16000);
  const source = context.createBufferSource();
  source.buffer = await context.decodeAudioData(file);
  source.connect(context.destination);
  source.start(0, start / 1000);
  const clip = await context.startRendering();
  const wav = encode(clip.getChannelData(0));
  const worker = new Worker("/pronunciation/worker.js", { type: "module" });
  let timer;
  try {
    const results = await new Promise((resolve, reject) => {
      timer = setTimeout(reject, 180000);
      worker.onmessage = ({ data }) => resolve(data);
      worker.onerror = reject;
      worker.postMessage(wav, [wav]);
    });
    if (!results) throw new Error("Unavailable");
    return JSON.stringify(results);
  } finally {
    clearTimeout(timer);
    worker.terminate();
  }
}
