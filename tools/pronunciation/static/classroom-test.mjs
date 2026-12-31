// Run via the ignored SQLx pronunciation_browser test with an ephemeral database.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { createReadStream, statSync } from "node:fs";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { control } from "./src/controls.js";

const {TEST_API: api, TEST_COURSE: course, TEST_TEACHER: teacher, TEST_STUDENT: student, TEST_LEARNER: learner} = process.env;
assert.match(api, /^http:\/\/127\.0\.0\.1:\d+$/);
const mode = process.env.TEST_MODE ?? "manual";
const manual = mode === "manual";
let resume;
const editing = new Promise(resolve => { resume = resolve; });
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
  await p.route("**/*",async route=>{
    const url=route.request().url();
    if (mode === "edit" && url.endsWith("/pronunciation") && route.request().method()==="POST") await editing;
    if(url.startsWith("http://localhost:3000/")) return route.continue({url:url.replace("http://localhost:3000",api)});
    if(url.startsWith(origin+"/")||url.startsWith("blob:"))return route.continue();
    errors.push("unexpected external network");
    return route.abort();
  });
  await p.addInitScript(token=>localStorage.setItem("auth_token",token),token);
  await p.goto(origin);
  if (mode === "tools") return p;
  await p.locator('.course-tile[data-course-id="'+course+'"] .tile-main').first().click();
  await button(p,"Speaking").click();
  await button(p,"New speaking review").click();
  const form = p.locator("form").filter({hasText:"New speaking review"});
  await form.locator("select").first().selectOption(learner);
  await form.getByLabel("Exercise title").fill("Synthetic sample");
  await form.getByLabel("Exercise questions").fill("Are you interested in fashion?\nWhat clothes do you wear?");
  await form.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer:Buffer.from(wav)});
  assert.equal(await form.getByRole("checkbox").count(),0);
  if(manual) await form.getByLabel("Prepare feedback").selectOption("manual");
  await button(p,manual ? "Save private review" : "Save private preview").click();
  return p;
}
async function checkTools() {
  const t = await open(teacher);
  const tools = t.locator(".teacher-tools");
  const requests = [];
  t.on("request", request => requests.push(request.url()));
  async function checkWidth(name) {
    for (const width of [320, 480, 768, 1050, 1101, 1280]) {
      await t.setViewportSize({width, height:900});
      assert.ok(await t.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth), name + " at " + width);
      assert.ok(await t.locator(".mast-inner nav button").evaluateAll(buttons =>
        buttons.every(b=>b.scrollWidth<=b.clientWidth && getComputedStyle(b).whiteSpace==="nowrap")));
      if (name==="review") {
        // The flex row stretches to fit the criterion label. Measure the score text alone.
        const scoreLines=await tools.locator("dd:visible").evaluateAll(scores => scores.map(score=>{
          const range=document.createRange();
          range.selectNodeContents(score);
          return range.getClientRects().length;
        }));
        assert.deepEqual(scoreLines,[1,1,1,1],"Score text should stay on one line at "+width);
      }
      if (process.env.TEST_SCREENSHOTS && [320,1280].includes(width)) {
        await t.screenshot({path:process.env.TEST_SCREENSHOTS + "/" + name + "-" + width + ".png",fullPage:true});
      }
    }
  }
  await button(t,"Tools").click();
  await tools.getByText("Coming soon").waitFor();
  await checkWidth("tools");
  const speaking=tools.getByRole("button",{name:/Speaking Assessment/});
  await speaking.click();
  await tools.getByText("Private review history").waitFor();
  await checkWidth("parts");
  for (const n of [2,3,1]) {
    await tools.getByRole("button",{name:new RegExp("Speaking Part "+n)}).click();
    await tools.getByLabel(n===2?"Cue card":"Exercise questions").waitFor();
    assert.equal(await tools.getByLabel("Student").count(),0);
    if(n!==1) await speaking.click();
  }
  await tools.getByLabel("Exercise title").fill("Synthetic sample");
  await tools.getByLabel("Exercise questions").fill("Are you interested in fashion?\nWhat clothes do you wear?");
  await tools.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer:Buffer.from(wav)});
  await checkWidth("setup");
  await button(tools,"Save private preview").click();
  await tools.locator(".voice-editor").waitFor();
  await tools.getByText(/Draft restored/).waitFor();
  await button(tools,"Load recording").click();
  await tools.locator("audio").waitFor();
  await tools.locator(".pronunciation summary").click();
  await tools.getByLabel("End (seconds)").fill("180");
  await button(tools,"Check with Azure").click();
  await tools.getByText("82.5/100").waitFor();
  await tools.locator(".pronunciation > summary").click();
  const transcript=tools.getByLabel("Transcript",{exact:true}).first();
  assert.equal(await transcript.inputValue(),"A little.");
  await transcript.fill("A little, yes.");
  await tools.getByLabel("Speaking",{exact:true}).check();
  await tools.locator(".criteria select").last().waitFor();
  for (const select of await tools.locator(".criteria select").all()) await select.selectOption("6.5");
  await button(tools,"View saved review").click();
  await tools.getByText("A little, yes.",{exact:true}).waitFor();
  await tools.locator(".estimate:visible").filter({hasText:"Speaking 6.5"}).waitFor();
  assert.equal(await tools.getByText(/Return feedback|for release|share them/).count(),0);
  await checkWidth("review");
  await button(tools,"Assess another recording").click();
  await button(tools,"Open review").click();
  await tools.getByText(/Draft restored/).waitFor();
  assert.equal(await transcript.inputValue(),"A little, yes.");
  await speaking.click();
  await button(tools,"Delete").click();
  await button(tools.getByRole("dialog"),"Delete").click();
  await tools.getByText("No speaking reviews yet.").waitFor();
  assert.ok(!requests.some(url=>url.includes("/enrollments")));
  const learnerPage=await open(student);
  await button(learnerPage,"Courses").waitFor();
  assert.equal(await button(learnerPage,"Tools").count(),0);
  assert.deepEqual(errors,[]);
  console.log("Teacher tools, private preview, scoring, history, deletion and student navigation passed");
}

try {
  if(mode==="tools") await checkTools();
  else await checkClassroom();
} finally {
  await browser.close();
  server.close();
}

async function checkClassroom() {
  const t=await open(teacher);
  const diagnostics=[];
  t.on("console", msg=>{
    if (msg.type()==="warning" && msg.text().includes("groq_pronunciation")) diagnostics.push(msg.text());
  });
  // In a background browser the app deliberately pauses preview polling.
  const panel=t.locator(".pronunciation summary");
  const checkStatus=button(t,"Check status");
  await panel.or(checkStatus).first().waitFor();
  if (await checkStatus.isVisible()) await checkStatus.click();
  await panel.click();
  const end=t.getByLabel("End (seconds)");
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
  const pronunciation=t.getByLabel("Pronunciation",{exact:true});
  const fluency=t.getByLabel("Fluency and coherence",{exact:true});
  const lexical=t.getByLabel("Lexical resource",{exact:true});
  const grammar=t.getByLabel("Grammatical range and accuracy",{exact:true});
  const reviewed=t.getByLabel(/I checked the transcript and feedback/);
  const initial=await pronunciation.inputValue();
  const originalFlow=await fluency.inputValue();
  const updated="Replay comfortable, then say it in a short sentence.";
  const teacherText="Teacher observation.";
  if (!manual) {
    assert.match(initial,/listening check/);
    assert.match(originalFlow,/transcript only/);
    await reviewed.check();
  }
  const saved=t.waitForResponse(r=>r.url().includes("/drafts/transcriber/") && r.request().method()==="PUT" && r.ok());
  if (manual) await t.getByLabel("Review words before sending examples to Groq").check();
  await azure.click();
  if(mode==="edit") {
    await pronunciation.fill(teacherText);
    resume();
  }
  await t.getByRole("button",{name:/^comfortable · 0\.10/}).waitFor();
  assert.equal(await praat.count(), 0);
  await t.getByText("82.5/100").waitFor();
  await t.getByText("76/100").waitFor();
  await t.getByText(/Lowest sound score/).waitFor();
  await t.getByText(/Groq reviews all included examples/).waitFor();
  if(mode==="partial") {
    assert.equal(await pronunciation.inputValue(),initial);
    assert.equal(await fluency.inputValue(),"Connect the two ideas. Practise pausing between phrases.");
    const status=await t.getByText(/The pronunciation comment did not pass/).textContent();
    assert.match(status,/One automatic retry was made/);
    const reference=status.match(/Reference ([a-f0-9]{12})/)[1];
    assert.deepEqual(diagnostics,["groq_pronunciation reference="+reference+" code=invalid_pronunciation attempts=2 pronunciation_reason=band_reference fluency_reason=none"]);
    await button(t,"Retry pronunciation feedback").click();
    await t.getByText(/Word choices saved/).waitFor();
    assert.equal(await button(t,"Retry pronunciation feedback").count(),0);
  }
  if(manual) {
    assert.equal(await t.locator(".speech-results textarea").inputValue(),"");
    await button(t,"Generate Groq feedback").click();
    await t.getByText(/Groq practice note/).waitFor();
    const note=t.locator(".speech-results textarea");
    assert.match(await note.inputValue(),/Replay comfortable/);
    await note.fill("Practise the first sound.");
    await pronunciation.fill(teacherText);
    await button(t,"Add to Pronunciation").click();
    assert.equal(await pronunciation.inputValue(),"Teacher observation.\nPractise the first sound.");
  } else {
    assert.equal(await fluency.inputValue(),"Connect the two ideas. Practise pausing between phrases.");
    assert.equal(await grammar.inputValue(),"Try a because clause.");
    assert.equal(await lexical.inputValue(),"Name a fabric.");
    assert.equal(await reviewed.isChecked(),false);
    assert.equal(await pronunciation.inputValue(),mode==="edit"?teacherText:updated);
    if(mode==="edit") await button(t,"Replace Pronunciation").waitFor();
    else await button(t,"Undo Pronunciation update").waitFor();
  }
  await saved;
  await t.locator(".draft-status[data-unsaved=true]").waitFor({state:"hidden"});
  const studentList = await fetch(base + "/transcriber", {headers:{Authorization:"Bearer " + student}});
  assert.equal(studentList.status,200);
  assert.deepEqual((await studentList.json()).items,[]);
  await button(t, "Back to reviews").click();
  if (manual) {
    const dialog = t.getByRole("dialog", {name:"Delete speaking review?"});
    await button(t, "Delete").click();
    await dialog.getByText("Synthetic sample").waitFor();
    assert.ok(await button(dialog, "Cancel").evaluate(el=>el===document.activeElement));
    await button(dialog, "Cancel").click();
    await dialog.waitFor({state:"hidden"});
    await button(t, "Delete").click();
    await t.keyboard.press("Escape");
    await dialog.waitFor({state:"hidden"});
  }
  await button(t, "Open review").click();
  await t.locator(".pronunciation summary").click();
  assert.equal(await end.inputValue(),"180");
  await button(t,"View saved assessment").click();
  await t.getByText(/No additional Azure usage/).waitFor();
  await t.getByText("82.5/100").waitFor();
  if (manual) {
    assert.equal(await pronunciation.inputValue(),"Teacher observation.\nPractise the first sound.");
  } else {
    if (mode==="edit") {
      assert.equal(await pronunciation.inputValue(),teacherText);
      await button(t,"Replace Pronunciation").click();
      assert.equal(await pronunciation.inputValue(),updated);
    } else {
      await button(t,"Undo Pronunciation update").click();
      assert.equal(await pronunciation.inputValue(),initial);
      await button(t,"View saved assessment").click();
      await button(t,"Replace Pronunciation").waitFor();
      assert.equal(await pronunciation.inputValue(),initial);
    }
    await button(t,"Undo Fluency and coherence update").click();
    assert.equal(await fluency.inputValue(),originalFlow);
    await fluency.fill("My own fluency comment.");
    assert.equal(await button(t,"Undo Fluency and coherence update").count(),0);
  }
  if (mode==="edit") {
    const list=t.locator(".replay-list");
    const action=name=>list.getByRole("button",{name});
    await t.getByText("Words 1–12 of 26").waitFor();
    await action(/^Exclude comfortable/).click();
    await action(/^Restore comfortable/).click();
    await action(/^Exclude comfortable/).click();
    await action("Next").click();
    await t.getByText("Words 13–24 of 26").waitFor();
    await action("Next").click();
    await t.getByText("Words 25–26 of 26").waitFor();
    assert.equal(await list.locator(".speech-word").count(),2);
    assert.ok(await action("Next").isDisabled());
    await action(/^Exclude awesome/).click();
    assert.ok(await button(t,"Preview feedback").isDisabled());
    await t.getByText("24 included · 2 excluded").waitFor();
    await t.setViewportSize({width:375,height:812});
    assert.ok(await list.evaluate(el=>el.scrollWidth<=el.clientWidth));
    await t.setViewportSize({width:1280,height:900});
    await button(t,"Update Groq feedback").click();
    await t.getByText(/Word choices saved/).waitFor();
    await t.getByText("Practise saying a short sentence clearly.").waitFor();
    assert.equal(await pronunciation.inputValue(),updated);
    await button(t,"View saved assessment").click();
    await action(/^Restore comfortable/).waitFor();
    await action("Next").click();
    await action("Next").click();
    await action(/^Restore awesome/).waitFor();
    await action("Previous").click();
    await t.getByText("Words 13–24 of 26").waitFor();
  }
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
  if (manual) {
    await button(t, "Back to reviews").click();
    await t.setViewportSize({width:375,height:812});
    await button(t, "Delete").click();
    const dialog = t.getByRole("dialog", {name:"Delete speaking review?"});
    assert.ok(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth));
    await button(dialog, "Delete").click();
    await t.getByText("No speaking reviews yet.").waitFor();
    const list = await fetch(base + "/transcriber", {headers:{Authorization:"Bearer " + teacher}});
    assert.deepEqual((await list.json()).items,[]);
  }
  assert.deepEqual(errors,[]);
  console.log(mode, "three-minute assessment, private feedback, saved intervals, reload and Praat fallback passed");
}
