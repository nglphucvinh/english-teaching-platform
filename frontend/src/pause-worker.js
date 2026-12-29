import { createAnalyzer } from "./analysis.js";

// Only canonical mono PCM from the teacher's own browser reaches this worker.
self.onmessage = async ({ data }) => {
  try {
    const analyze = await createAnalyzer();
    self.postMessage(analyze(data));
  } catch {
    self.postMessage(null);
  }
};
