import { copyFile, mkdir } from "node:fs/promises";

for (const dir of ["js", "dist"]) {
  await mkdir("dist/praat/" + dir, { recursive: true });
}
for (const file of ["index.html", "style.css", "ui.js", "controls.js", "worker.js", "analysis.js"]) {
  await copyFile("src/" + file, "dist/" + file);
}
for (const file of ["js/praat-wasm.mjs", "js/classes.mjs", "dist/praat.mjs", "dist/praat.wasm"]) {
  await copyFile("node_modules/praat-wasm/" + file, "dist/praat/" + file);
}
