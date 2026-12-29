// Run via the ignored SQLx pronunciation_browser test with an ephemeral database.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { createReadStream, statSync } from "node:fs";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { control } from "./src/controls.js";

const {TEST_API: api, TEST_COURSE: course, TEST_TEACHER: teacher, TEST_STUDENT: student, TEST_LEARNER: learner} = process.env;
assert.match(api, /^http:\/\/127\.0\.0\.1:\d+$/);
const base = api + "/api/courses/" + course;
// Repeat the three-second control to exercise the full classroom clip limit.
const sample = new Uint8Array(control("pause"));
const pcm = sample.subarray(44);
const wav = new Uint8Array(44 + 60 * pcm.length);
wav.set(sample.subarray(0, 44));
for (let i = 0; i < 60; i++) wav.set(pcm, 44 + i * pcm.length);
const header = new DataView(wav.buffer);
header.setUint32(4, wav.length - 8, true);
header.setUint32(40, wav.length - 44, true);
const types = {".html":"text/html",".wasm":"application/wasm",".css":"text/css",".js":"text/javascript",
  ".txt":"text/plain",".mjs":"text/javascript",".jpg":"image/jpeg"};
const server=createServer((req,res)=>{
  const path=req.url==="/"?"/index.html":req.url;
  if (!/^\/[\w./-]+$/.test(path)||path.includes("..")||!types[extname(path)]) return res.writeHead(404).end();
  const file="../frontend/dist"+path;
  try {
    res.writeHead(200,{"Content-Type":types[extname(path)],"Content-Length":statSync(file).size});
    createReadStream(file).pipe(res);
  } catch {res.writeHead(404).end();}
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const origin="http://127.0.0.1:"+server.address().port;
const browser=await chromium.launch({channel:"chrome"});
const errors=[];
const button=(p,name)=>p.getByRole("button",{name,exact:true});
async function open(token) {
  const p=await browser.newPage();
  p.setDefaultTimeout(18000);
  p.on("dialog",d=>{errors.push("Unexpected confirmation dialog"); return d.dismiss();});
  p.on("pageerror",e=>{console.log(e.message); errors.push(e.message);});
  await p.route("**/*",route=>{
    const url=route.request().url();
    if(url.startsWith("http://localhost:3000/")) return route.continue({url:url.replace("http://localhost:3000",api)});
    if(url.startsWith(origin+"/")||url.startsWith("blob:"))return route.continue();
    errors.push("unexpected external network");
    return route.abort();
  });
  await p.addInitScript(token=>localStorage.setItem("auth_token",token),token);
  await p.goto(origin);
  await p.locator('.course-tile[data-course-id="'+course+'"] .tile-main').first().click();
  await button(p,"Speaking").click();
  await button(p,"New speaking review").click();
  const form = p.locator("form").filter({hasText:"New speaking review"});
  await form.locator("select").first().selectOption(learner);
  await form.getByLabel("Exercise title").fill("Synthetic sample");
  await form.getByLabel("Exercise questions").fill("What clothes do you wear?");
  await form.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer:Buffer.from(wav)});
  assert.equal(await form.getByRole("checkbox").count(),0);
  await form.getByLabel("Prepare feedback").selectOption("manual");
  await button(p,"Save private review").click();
  return p;
}
try {
  const t=await open(teacher);
  await t.locator(".pronunciation summary").click();
  const end=t.locator(".pronunciation input").last();
  const guidance = t.locator("#clip-guidance");
  const azure = button(t, "Check with Azure");
  const praat = button(t, "Check pauses with Praat");
  await azure.waitFor();
  assert.equal(await t.getByRole("button",{name:/Azure permission|Refresh permission/}).count(),0);
  await end.fill("72");
  assert.ok(await azure.isDisabled());
  await guidance.getByText(/choose “Load recording” above/).waitFor();
  await button(t,"Load recording").click();
  await guidance.waitFor({state:"hidden"});
  assert.ok(await azure.isEnabled());
  await end.fill("180.001");
  await guidance.getByText(/exceeds 3 minutes/).waitFor();
  assert.ok(await azure.isDisabled());
  assert.ok(await button(t, "Play selection").isDisabled());
  await end.fill("0.5");
  await guidance.getByText(/at least 1 second/).waitFor();
  await end.fill("180");
  await button(t,"Play selection").click();
  assert.equal(await praat.count(), 0);
  await azure.click();
  await t.getByRole("button",{name:/comfortable · 0\.10/}).waitFor();
  assert.equal(await praat.count(), 0);
  await t.getByText("82.5/100").waitFor();
  await t.getByText("76/100").waitFor();
  await t.getByText(/Groq practice note/).waitFor();
  await t.getByText(/Lowest sound score/).waitFor();
  const note=t.locator(".speech-results textarea");
  assert.match(await note.inputValue(),/Replay comfortable/);
  await note.fill("Practise the first sound.");
  const pronunciation=t.getByLabel("Pronunciation",{exact:true});
  await pronunciation.fill("Teacher observation.");
  await button(t,"Add to Pronunciation").click();
  assert.equal(await pronunciation.inputValue(),"Teacher observation.\nPractise the first sound.");
  await t.getByText(/Last saved/).first().waitFor();
  const studentList = await fetch(base + "/transcriber", {headers:{Authorization:"Bearer " + student}});
  assert.equal(studentList.status,200);
  assert.deepEqual((await studentList.json()).items,[]);
  await button(t, "Back to reviews").click();
  await button(t, "Open review").click();
  await t.locator(".pronunciation summary").click();
  assert.equal(await end.inputValue(),"180");
  await button(t,"View saved assessment").click();
  await t.getByText(/No additional Azure usage/).waitFor();
  await t.getByText("82.5/100").waitFor();
  assert.equal(await pronunciation.inputValue(),"Teacher observation.\nPractise the first sound.");
  await end.fill("178.875");
  await t.locator(".pronunciation select").selectOption("[0,180000]");
  assert.equal(await end.inputValue(),"180");
  await end.fill("179");
  assert.ok(await azure.isDisabled());
  await guidance.getByText(/choose “Load recording” above/).waitFor();
  await button(t, "Load recording").click();
  await guidance.waitFor({state:"hidden"});
  await button(t, "Play selection").click();
  await azure.click();
  await t.getByText(/Azure could not complete/).waitFor();
  await praat.click();
  await t.getByRole("button",{name:/Pause · 1\.0.*1\.9/}).first().waitFor({timeout:60000});
  assert.deepEqual(errors,[]);
  console.log("Three-minute assessment, private recording, editable Groq note, saved intervals, reload and Praat fallback passed");
} finally {
  await browser.close();
  server.close();
}
