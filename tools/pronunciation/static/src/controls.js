// The three portable controls from controls.py, generated entirely in memory.
export const rate = 16000;

export function control(id) {
  if (!["pause", "short", "silent"].includes(id)) throw new Error("Unknown control");
  const gap = id === "short" ? 1600 : rate;
  const frames = id === "silent" ? rate : 2 * rate + gap;
  const wav = new ArrayBuffer(44 + frames * 2);
  const view = new DataView(wav);
  function tag(offset, value) {
    for (let i = 0; i < value.length; i++) view.setUint8(offset + i, value.charCodeAt(i));
  }
  tag(0, "RIFF");
  view.setUint32(4, wav.byteLength - 8, true);
  tag(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  tag(36, "data");
  view.setUint32(40, frames * 2, true);
  if (id !== "silent") {
    for (let i = 0; i < rate; i++) {
      const sample = i % 80 < 40 ? 8192 : -8192;
      view.setInt16(44 + i * 2, sample, true);
      view.setInt16(44 + (i + rate + gap) * 2, sample, true);
    }
  }
  return wav;
}
