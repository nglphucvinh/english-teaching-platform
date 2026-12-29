// Keep the classroom worker same-origin. No public Space or third-party runtime requests.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const pilot = join(root, "../tools/pronunciation/static");
const cache = join(root, "../target/classroom-praat");
const dest = join(process.env.TRUNK_STAGING_DIR, "pronunciation");
const lock = join(cache, "package-lock.json");
const installed = join(cache, "node_modules/praat-wasm");
const expected = join(pilot, "package-lock.json");
if (!existsSync(join(installed, "dist/praat.wasm")) ||
    !existsSync(lock) || !readFileSync(lock).equals(readFileSync(expected))) {
  mkdirSync(cache, { recursive: true });
  copyFileSync(join(pilot, "package.json"), join(cache, "package.json"));
  copyFileSync(expected, lock);
  execFileSync("npm", ["ci", "--omit=dev", "--ignore-scripts", "--no-fund", "--no-audit"],
    { cwd: cache, stdio: "inherit" });
}
for (const name of ["js/praat-wasm.mjs", "js/classes.mjs", "dist/praat.mjs", "dist/praat.wasm"]) {
  const path = join(dest, "praat", name);
  mkdirSync(dirname(path), { recursive: true });
  copyFileSync(join(installed, name), path);
}
copyFileSync(join(pilot, "src/analysis.js"), join(dest, "analysis.js"));
copyFileSync(join(root, "src/pause-worker.js"), join(dest, "worker.js"));
copyFileSync(join(root, "praat-notice.txt"), join(dest, "NOTICE.txt"));
