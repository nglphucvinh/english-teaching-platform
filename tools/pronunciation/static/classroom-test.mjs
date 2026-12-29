// Run via the ignored SQLx pronunciation_browser test with an ephemeral database.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { createReadStream, statSync } from "node:fs";
import { randomUUID } from "node:crypto";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { control } from "./src/controls.js";

const {TEST_API: api, TEST_COURSE: course, TEST_TEACHER: teacher, TEST_STUDENT: student, TEST_LEARNER: learner} = process.env;
assert.match(api, /^http:\/\/127\.0\.0\.1:\d+$/);
const base = api + "/api/courses/" + course;
const headers = { Authorization: "Bearer " + teacher };
const upload = await fetch(base + "/assignment-files?speaking=true", {
  method: "POST", body: control("pause"),
  headers: {...headers, "Idempotency-Key": randomUUID().replaceAll("-", ""), "X-Material-Name":"test.wav"}
});
assert.equal(upload.status, 201);
const review = await fetch(base + "/transcriber", {
  method: "POST", headers: {...headers,"Content-Type":"application/json"},
  body:JSON.stringify({student_id:Number(learner),file_id:await upload.json(),title:"Synthetic sample",
    part:"1",questions:["What clothes do you wear?"],ai_mode:"manual",storage_confirmed:true,
    permission_requested:false,provider_permission:false})
});
assert.equal(review.status,201);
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
  p.on("dialog",d=>d.accept());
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
  await button(p,"Open review").click();
  return p;
}
try {
  const t=await open(teacher);
  await button(t,"Load recording").click();
  await t.locator(".pronunciation summary").click();
  const end=t.locator(".pronunciation input").last();
  await end.fill("3");
  await end.blur();
  await button(t,"Play selection").click();
  await button(t,"Check pauses with Praat").click();
  await t.getByRole("button",{name:/Pause · 1\.0.*1\.9/}).waitFor();
  await end.fill("6");
  await end.blur();
  await button(t,"Ask for Azure permission").click();
  await t.getByText(/select a range within it/).waitFor();
  await end.fill("3");
  await end.blur();
  await button(t,"Ask for Azure permission").click();
  await t.getByText(/Waiting for permission for/).waitFor();
  const s=await open(student);
  await button(s,"Allow Azure for this clip").click();
  await button(s,"Withdraw Azure permission").waitFor();
  await button(t,"Refresh permission").click();
  const azure = button(t, "Check with Azure");
  const praat = button(t, "Check pauses with Praat");
  await azure.waitFor();
  assert.equal(await praat.count(), 0);
  await azure.click();
  await t.getByRole("button",{name:/comfortable · 0.10/}).waitFor();
  assert.equal(await praat.count(), 0);
  await azure.click();
  await t.getByText(/Azure could not complete/).waitFor();
  await praat.click();
  await t.getByRole("button",{name:/Pause · 1\.0.*1\.9/}).waitFor();
  assert.ok(!(await s.locator("body").innerText()).includes("comfortable"));
  await button(s,"Withdraw Azure permission").click();
  await button(s,"Allow Azure for this clip").waitFor();
  await button(t,"Refresh permission").click();
  await t.getByText(/Waiting for permission for/).waitFor();
  assert.equal(await t.getByRole("button",{name:/comfortable|Pause ·/}).count(),0);
  assert.deepEqual(errors,[]);
  console.log("Azure priority, quota fallback to browser Praat, permission and withdrawal passed");
} finally {
  await browser.close();
  server.close();
}
