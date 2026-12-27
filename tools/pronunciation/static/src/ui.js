import { control, rate } from "./controls.js";

const el = id => document.getElementById(id);
const options = document.querySelectorAll("[data-id]");
const canvas = document.querySelector("canvas");
const audio = new Audio();
audio.volume = 0.18;
let worker, timeout, current, samples, duration, gap, animation;

function draw() {
  const width = canvas.clientWidth;
  const scale = devicePixelRatio || 1;
  const ctx = canvas.getContext("2d");
  canvas.width = width * scale;
  canvas.height = 165 * scale;
  ctx.scale(scale, scale);
  const x = seconds => seconds * width / duration;
  ctx.font = "11px monospace";
  const step = duration > 2 && width > 450 ? 0.5 : duration < 2 ? 0.25 : 1;
  for (let t = 0; t <= duration; t += step) {
    ctx.fillStyle = "#2b4944";
    ctx.fillRect(x(t), 8, 1, 120);
    ctx.textAlign = t === 0 ? "left" : x(t) > width - 24 ? "right" : "center";
    ctx.fillStyle = "#b3cbc2";
    ctx.fillText(t + "s", x(t), 150);
  }
  ctx.fillStyle = "#70988c";
  ctx.fillRect(0, 68, width, 1);
  if (gap) {
    const [start, end] = gap.map(x);
    ctx.fillStyle = "#ffd08722";
    ctx.fillRect(start, 8, end - start, 120);
    ctx.fillStyle = "#ffd087";
    for (const edge of [start, end]) ctx.fillRect(edge, 8, 2, 120);
    ctx.textAlign = "center";
    ctx.font = "bold 13px monospace";
    ctx.fillText((gap[1] - gap[0]).toFixed(2) + " s", (start + end) / 2, 54);
  }
  ctx.fillStyle = "#9aebc0";
  for (let i = 0; i < width; i += 5) {
    const sample = samples[Math.floor(i * samples.length / width)];
    if (sample) ctx.fillRect(i, 26, 2.5, 84);
  }
  if (audio.currentTime) {
    ctx.fillStyle = "#fff";
    ctx.fillRect(x(audio.currentTime), 3, 2, 131);
  }
  el("clock").textContent = audio.currentTime.toFixed(2) + " / " + duration.toFixed(2) + " s";
}

function report(value, detail, note) {
  el("value").textContent = value;
  el("detail").textContent = detail;
  el("note").textContent = note;
}

function unavailable() {
  clearTimeout(timeout);
  worker?.terminate();
  worker = null;
  report("Unavailable", "Praat could not start", "Check your connection and browser support for WebAssembly.");
  el("retry").hidden = false;
}

function receive({ data }) {
  if (data.id !== current) return;
  clearTimeout(timeout);
  if (data.error) return unavailable();
  gap = data.result.internal_gaps_s?.[0];
  if (data.result.status === "withheld") {
    report("Withheld", "The whole sample is silent", "Praat needs sound on both sides to measure an internal pause.");
  } else if (!gap) {
    report("No pause", "The 0.10 s gap is below the threshold", "Only quiet intervals lasting at least 0.25 s are marked.");
  } else {
    report((gap[1] - gap[0]).toFixed(3) + " s", gap[0].toFixed(3) + " – " + gap[1].toFixed(3) + " s",
      "The inserted gap is 1.00 s. Praat estimates its edges from changes in sound intensity.");
  }
  draw();
}

function select(id) {
  current = id;
  gap = undefined;
  for (const button of options) button.setAttribute("aria-pressed", button.dataset.id === id);
  audio.pause();
  if (audio.src) URL.revokeObjectURL(audio.src);
  const wav = control(id);
  samples = new Int16Array(wav, 44);
  duration = samples.length / rate;
  audio.src = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
  el("track").textContent = id === "silent" ? "Digital silence" : "200 Hz · Mono";
  el("retry").hidden = true;
  // Replacing the media source can cancel the queued pause event.
  playback();
  clearTimeout(timeout);
  if (worker) report("Measuring…", "Analyzing the sample", "Running Praat locally.");
  try {
    worker ??= new Worker("./worker.js", { type: "module" });
    worker.onmessage = receive;
    worker.onerror = unavailable;
    worker.postMessage(id);
    timeout = setTimeout(unavailable, 60000);
  } catch {
    unavailable();
  }
}

function animate() {
  draw();
  if (!audio.paused) animation = requestAnimationFrame(animate);
}
function playback() {
  cancelAnimationFrame(animation);
  el("play-label").textContent = audio.paused ? "Play sample" : "Pause";
  el("play").classList.toggle("playing", !audio.paused);
  animate();
}
audio.onplay = audio.onpause = playback;
el("play").onclick = async () => {
  if (!audio.paused) return audio.pause();
  try { await audio.play(); }
  catch (error) {
    if (error.name !== "AbortError") el("play-label").textContent = "Retry audio";
  }
};
el("retry").onclick = () => {
  report("Loading…", "Restarting Praat", "Downloading the analyzer.");
  select(current);
};
for (const button of options) button.onclick = () => select(button.dataset.id);
select("pause");
new ResizeObserver(draw).observe(canvas);
