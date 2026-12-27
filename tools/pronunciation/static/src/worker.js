import { createAnalyzer } from "./analysis.js";
import { control } from "./controls.js";

let engine;
self.onmessage = async ({ data: id }) => {
  try {
    const wav = control(id);
    engine ??= createAnalyzer();
    const analyze = await engine;
    self.postMessage({ id, result: analyze(wav) });
  } catch {
    self.postMessage({ id, error: true });
  }
};
