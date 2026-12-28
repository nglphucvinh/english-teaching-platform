// Local only. Never copy this harness, reports or WAVs to the public Space.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { control } from "./src/controls.js";

const json = async file => JSON.parse(await readFile(file, "utf8"));
const hashes = await json("../space/fixtures.json");
const sha = data => createHash("sha256").update(data).digest("hex");
for (const id of ["pause", "short", "silent"]) {
  assert.equal(sha(new Uint8Array(control(id))), hashes[id]);
}
assert.throws(() => control("unknown"));

const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript",
  ".css": "text/css", ".wasm": "application/wasm" };
const requests = [];
const server = createServer(async (req, res) => {
  const path = req.url === "/" ? "/index.html" : req.url;
  requests.push([req.method, path]);
  if (req.method !== "GET" || !/^\/[a-zA-Z0-9/.-]+$/.test(path) || path.includes("..")) {
    return res.writeHead(403).end();
  }
  try {
    const bytes = await readFile("dist" + path);
    res.writeHead(200, { "Content-Type": types[extname(path)] }).end(bytes);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const origin = "http://127.0.0.1:" + server.address().port;
let browser;
try {
  browser = await chromium.launch({ channel: "chrome" });
  const page = await browser.newPage({ viewport: { width: 1120, height: 850 } });
  page.setDefaultTimeout(10000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  page.on("console", message => { if (message.type() === "error") console.log(message.text()); });
  page.on("request", req => {
    if (!req.url().startsWith(origin + "/") && !req.url().startsWith("blob:" + origin)) {
      errors.push("Unexpected request " + req.url());
    }
  });
  const result = text => page.locator("#value").getByText(text, { exact: true }).waitFor();
  const sample = id => page.locator('[data-id="' + id + '"]').click();
  const start = performance.now();
  await page.goto(origin);
  await result("0.960 s");
  console.log(browser.version(), "first local result (ms)", Math.round(performance.now() - start));
  assert.equal(await page.locator("#detail").textContent(), "1.025 – 1.985 s");
  assert.equal(await page.locator("input,form").count(), 0);
  if (process.env.SCREENSHOTS) await page.screenshot({ path: "../.local/desktop.png", fullPage: true });
  const count = requests.length;
  await page.locator("#play").click();
  await page.getByRole("button", { name: "Pause", exact: true }).waitFor();
  await page.waitForFunction(() => !document.querySelector("#clock").textContent.startsWith("0.00"));
  await sample("short");
  await result("No pause");
  await page.getByRole("button", { name: "Play sample" }).waitFor();
  await sample("silent");
  await result("Withheld");
  await sample("pause");
  await result("0.960 s");
  assert.equal(requests.length, count, "Controls should make no HTTP requests");
  for (const width of [375, 320]) {
    await page.setViewportSize({ width, height: 810 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    if (width === 375 && process.env.SCREENSHOTS) {
      await page.screenshot({ path: "../.local/mobile.png", fullPage: true });
    }
  }
  console.log("Controls, playback, mobile layout and local-only requests passed");

  if (process.argv.includes("--voices")) {
    const report = await json("../.local/report.json");
    const cases = Object.keys(hashes).filter(name => name.includes("-"));
    assert.equal(cases.length, 10);
    const [worker] = page.workers();
    await worker.evaluate(async () => {
      const { createAnalyzer } = await import("./analysis.js");
      self.analyze = await createAnalyzer();
    });
    for (const name of cases) {
      const wav = await readFile("../.local/fixtures/" + name + ".wav");
      assert.equal(sha(wav), hashes[name]);
      assert.equal(report.fixtures[name], hashes[name]);
      const expected = report.engines.praat.results[name];
      const { output, ms } = await worker.evaluate(base64 => {
        const bytes = Uint8Array.from(atob(base64), ch => ch.charCodeAt(0));
        const start = performance.now();
        const output = self.analyze(bytes.buffer);
        return { output, ms: performance.now() - start };
      }, wav.toString("base64"));
      assert.deepEqual(output, expected.withheld
        ? { status: "withheld", reason: "silence" }
        : { status: "ok", internal_gaps_s: expected.internal_gaps_s }, name);
      console.log(name, ms.toFixed(1), "ms");
    }
  }

  await page.route("**/praat.wasm", route => route.abort());
  await page.reload();
  await result("Unavailable");
  await page.unroute("**/praat.wasm");
  await page.locator("#retry").click();
  await result("0.960 s");
  assert.deepEqual(errors, []);
  assert.ok(requests.every(([method, url]) => method === "GET" && types[extname(url)]));
  console.log("Download failure and retry passed");
} finally {
  await browser?.close();
  server.close();
}
