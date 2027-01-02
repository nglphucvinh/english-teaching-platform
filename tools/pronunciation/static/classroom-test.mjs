// Run via the ignored SQLx pronunciation_browser test with an ephemeral database.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { createReadStream, statSync } from "node:fs";
import { extname } from "node:path";
import { chromium, errors as playwrightErrors } from "playwright-core";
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
const durationMs = mode === "tools" ? 147989 : mode === "edit" ? 183000 : 180000;
const wav = new Uint8Array(44 + durationMs * 32);
wav.set(sample.subarray(0, 44));
for (let offset = 44; offset < wav.length; offset += pcm.length) {
  wav.set(pcm.subarray(0, wav.length - offset), offset);
}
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
let expectingReload = false;
let expectingDraftWarning = false;
let expectingPreviewRetry = false;
const button=(p,name)=>p.getByRole("button",{name,exact:true});
const leaveDialog = page => page.getByRole("dialog", {name:"Leave this review?"});
const unloadBlocked = page => page.evaluate(() =>
  !window.dispatchEvent(new Event("beforeunload", {cancelable:true})));

async function checkSounds(page, list) {
  const row=list.locator(".speech-word").first();
  await row.locator(".word-details > summary").press("Enter");
  const details=row.locator(".sound-details");
  assert.equal(await details.getAttribute("open"),null);
  await details.locator("summary").press("Enter");
  const sounds=details.getByRole("button");
  assert.equal(await sounds.count(),9);
  assert.equal(await sounds.first().getAttribute("aria-pressed"),"true");
  await details.getByText(/expected \/k\/ first/).waitFor();
  await sounds.nth(1).press("Space");
  await details.getByText(/tied \/ə\/ and \/ʌ\//).waitFor();
  if(mode==="edit") {
    for (const width of [320,375,1280]) {
      await page.setViewportSize({width,height:900});
      assert.ok(await list.evaluate(el=>el.scrollWidth<=el.clientWidth));
      assert.ok(await sounds.evaluateAll(items=>items.every(b=>b.offsetWidth>=44 && b.offsetHeight>=44)));
      if(process.env.TEST_SCREENSHOTS) {
        await row.screenshot({path:process.env.TEST_SCREENSHOTS+"/sounds-"+width+".png"});
      }
    }
  }
  await sounds.nth(2).click();
  await details.getByText(/ranked \/n\/ first/).waitFor();
  await sounds.nth(3).click();
  await details.getByText(/No match estimate/).waitFor();
  await list.getByText("26 included · 0 excluded").waitFor();
  await details.locator("summary").click();
  const legacy=list.locator(".speech-word").nth(1);
  await legacy.locator(".word-details > summary").click();
  await legacy.getByText("Lowest sound score · ih · 61/100").waitFor();
  assert.equal(await legacy.locator(".sound-details").count(),0);
  await legacy.locator(".word-details > summary").click();
}

async function checkProgress(page, panel, tools) {
  const progress = panel.locator(".check-progress");
  const sticky = button(page, "Return to pronunciation check");
  const dialog = leaveDialog(page);
  const stay = button(dialog,"Stay on this page");
  await progress.waitFor();
  assert.ok(await button(panel,"Checking…").isDisabled());
  assert.ok(await panel.getByLabel("End (seconds)").isDisabled());
  await progress.getByText(/Analyzing a 2:28 clip/).waitFor();
  await progress.getByText(/Elapsed 00:0[1-9]/).waitFor();
  assert.ok(await unloadBlocked(page));
  expectingReload = true;
  const [reloadWarning] = await Promise.all([
    page.waitForEvent("dialog"), page.evaluate(() => location.reload())
  ]);
  expectingReload = false;
  assert.equal(reloadWarning.type(), "beforeunload");
  await progress.waitFor();
  for (const width of [1280, 375, 320]) {
    await page.setViewportSize({width,height:800});
    assert.ok(await progress.evaluate(el => el.scrollWidth <= el.clientWidth));
    if (process.env.TEST_SCREENSHOTS && width !== 320) {
      await panel.screenshot({path:process.env.TEST_SCREENSHOTS + "/progress-" + width + ".png"});
    }
  }
  await page.evaluate(() => window.scrollTo(0,document.body.scrollHeight));
  await sticky.waitFor();
  assert.ok(await sticky.evaluate(el => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().bottom <= innerHeight));
  if (process.env.TEST_SCREENSHOTS) {
    await sticky.screenshot({path:process.env.TEST_SCREENSHOTS + "/sticky-320.png"});
  }
  await sticky.click();
  await sticky.waitFor({state:"hidden"});
  assert.ok(await progress.evaluate(el => document.activeElement === el));
  await panel.locator("summary").click();
  await sticky.click();
  await progress.waitFor();
  await button(tools,"Tools").click();
  await dialog.waitFor();
  assert.ok(await stay.evaluate(el => document.activeElement === el));
  if (process.env.TEST_SCREENSHOTS) {
    await dialog.screenshot({path:process.env.TEST_SCREENSHOTS + "/stay-320.png"});
  }
  await stay.click();
  await button(tools,"Speaking Assessment").click();
  await dialog.waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({state:"hidden"});
  await page.setViewportSize({width:1280,height:900});
  await button(page,"Sign out").click();
  await stay.click();
  await button(page,"Calendar").click();
  await dialog.waitFor();
  if (process.env.TEST_SCREENSHOTS) {
    await dialog.screenshot({path:process.env.TEST_SCREENSHOTS + "/stay-1280.png"});
  }
  await button(dialog,"Leave anyway").click();
  await tools.waitFor({state:"hidden"});
  assert.ok(await unloadBlocked(page));
  await button(page,"Tools").click();
  await progress.waitFor();
  assert.equal(await panel.getByLabel("End (seconds)").inputValue(), "147.989");
}

const suggestedOverall = "Link your ideas and practise the last sound in jeans.";

async function checkOverall(page, reviewed) {
  const box = page.locator(".overall-feedback");
  const field = box.getByLabel("Overall feedback (required)");
  const suggest = button(box, "Suggest update");
  const apply = button(box, "Use suggestion");
  await box.getByText(/IELTS comments changed/).waitFor();
  assert.equal(await field.inputValue(), "Add a reason.");
  if (process.env.TEST_SCREENSHOTS) await box.screenshot({path:process.env.TEST_SCREENSHOTS+"/overall-initial.png"});
  await page.route("**/overall", route => route.fulfill({
    status:502, headers:{"access-control-allow-origin":"*"}
  }), {times:1});
  await suggest.click();
  await box.getByRole("alert").waitFor();
  assert.equal(await field.inputValue(), "Add a reason.");
  await button(box, "Retry").click();
  await box.getByText(suggestedOverall).waitFor();
  for (const width of [320, 375, 1280]) {
    await page.setViewportSize({width,height:900});
    assert.ok(await box.evaluate(el => el.scrollWidth <= el.clientWidth));
    if (process.env.TEST_SCREENSHOTS) await box.screenshot({path:process.env.TEST_SCREENSHOTS+"/overall-"+width+".png"});
  }
  await button(box,"Try again").click();
  await button(box,"Keep mine").click();
  assert.equal(await field.inputValue(),"Add a reason.");
  await box.getByText(/IELTS comments changed/).waitFor({state:"hidden"});
  let resumeRequest;
  const gate = new Promise(resolve => { resumeRequest = resolve; });
  await page.route("**/overall",async route=>{
    await gate;
    await route.fulfill({status:200,json:"Outdated suggestion.",headers:{"access-control-allow-origin":"*"}});
  },{times:1});
  const response = page.waitForResponse(r=>r.url().endsWith("/overall") && r.request().method()==="POST");
  await suggest.click();
  await button(box,"Drafting…").waitFor();
  await field.fill("Teacher’s revised goal.");
  resumeRequest();
  await response;
  await suggest.click();
  await apply.waitFor();
  await page.getByLabel("Lexical resource",{exact:true}).fill("Use the word linen.");
  await apply.waitFor({state:"hidden"});
  await box.getByText(/IELTS comments changed/).waitFor();
  await reviewed.check();
  await suggest.click();
  await box.getByText("Describe a shirt using the word linen.").waitFor();
  assert.equal(await field.inputValue(),"Teacher’s revised goal.");
  await apply.click();
  assert.equal(await field.inputValue(),"Describe a shirt using the word linen.");
  assert.equal(await reviewed.isChecked(),false);
  await page.locator(".draft-status[data-unsaved=true]").waitFor({state:"hidden"});
}

async function open(token) {
  const p=await browser.newPage();
  p.setDefaultTimeout(18000);
  p.on("dialog",d=>{
    if (expectingPreviewRetry && d.type()==="confirm" && d.message().includes("Retry the private preview")) {
      expectingPreviewRetry=false;
      return d.accept();
    }
    if (expectingDraftWarning && d.type()==="confirm" && d.message().includes("unsaved")) {
      expectingDraftWarning=false;
    } else if (!expectingReload || d.type() !== "beforeunload") errors.push("Unexpected confirmation dialog");
    return d.dismiss();
  });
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
  if (["tools","notifications","previews","part-one"].includes(mode)) return p;
  await p.locator('.course-tile[data-course-id="'+course+'"] .tile-main').first().click();
  await button(p,"Speaking").click();
  await button(p,"New speaking review").click();
  const form = p.locator("form").filter({hasText:"New speaking review"});
  await form.locator("select").first().selectOption(learner);
  await form.getByLabel("Exercise title").fill("Synthetic sample");
  await form.getByLabel("Exercise questions").fill("Are you interested in fashion?\nWhat clothes do you wear?");
  await form.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer:Buffer.from(wav)});
  const simple=form.getByLabel("Use simple English for feedback (A2)");
  assert.equal(await simple.isChecked(),false);
  if(manual) {
    await simple.check();
    await form.getByLabel("Prepare feedback").selectOption("manual");
    assert.equal(await form.getByRole("checkbox").count(),0);
    await form.getByLabel("Prepare feedback").selectOption("private");
    assert.equal(await simple.isChecked(),false);
    await form.getByLabel("Prepare feedback").selectOption("manual");
  }
  await button(p,manual ? "Save private review" : "Save private preview").click();
  return p;
}
async function checkPartOne() {
  const page = await open(teacher);
  const tools = page.locator(".teacher-tools");
  await button(page,"Tools").click();
  await tools.getByRole("button",{name:/Speaking Assessment/}).click();
  await tools.getByRole("button",{name:/Speaking Part 1/}).click();
  await tools.getByLabel("Exercise title").fill("Part one demonstration");
  await tools.getByLabel("Exercise questions").fill("Are you interested in fashion?\nWhat clothes do you wear?");
  const upload = buffer => tools.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer});
  const longer = Buffer.concat([Buffer.from(wav), Buffer.alloc(32000)]);
  longer.writeUInt32LE(longer.length-8,4);
  longer.writeUInt32LE(longer.length-44,40);
  await upload(longer);
  const dialog = tools.getByRole("dialog",{name:/Choose up to 3 minutes/});
  await dialog.getByText(/3:01/).waitFor();
  async function capture(name, anchor) {
    if (!process.env.TEST_SCREENSHOTS) return;
    if (anchor) await tools.locator(anchor).evaluate(el=>el.scrollIntoView({block:"start"}));
    await page.screenshot({path:process.env.TEST_SCREENSHOTS+"/"+name+".png"});
  }
  await capture("choose-clip");
  await button(dialog,"Select timestamps").click();
  await tools.getByLabel("End (seconds)",{exact:true}).fill("180.001");
  const save = button(tools,"Save private preview");
  assert.ok(await save.isDisabled());
  await tools.getByLabel("Start (seconds)",{exact:true}).fill("1");
  assert.ok(await save.isEnabled());
  for(const width of [320,1280]){
    await page.setViewportSize({width,height:900});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth));
  }
  await capture("timestamps",".tools-bar");
  await button(tools,"Choose after saving").click();
  await tools.getByText("Choose a clip after saving",{exact:true}).waitFor();
  assert.ok(await save.isEnabled());
  await button(tools,"Remove recording").click();
  await upload(Buffer.from(wav));
  await tools.getByText("Automatic pronunciation check",{exact:true}).waitFor();
  await tools.getByText("✓ Whole recording").waitFor();
  await tools.getByText(/Azure will check the full 3:00/).waitFor();
  const seek = tools.getByRole("slider",{name:"Playback position"});
  await seek.waitFor();
  assert.equal(await tools.locator(".p1-wave span").count(),74);
  await capture("setup",".tools-bar");
  await seek.press("ArrowRight");
  assert.ok(await tools.locator("audio").evaluate(el=>el.currentTime>0));
  await button(tools,"Play recording").click();
  await button(tools,"Pause recording").click();
  assert.equal(await dialog.count(),0);
  const checks=[];
  page.on("request",r=>{
    if(r.method()==="POST" && r.url().endsWith("/pronunciation")) checks.push(r.postDataJSON());
  });
  await save.click();
  await tools.getByText("Ready for review",{exact:true}).waitFor();
  await seek.waitFor();
  await capture("review",".p1-title");
  assert.ok(await button(tools,"Regenerate feedback").isDisabled());
  await button(tools,"View saved review").click();
  await seek.waitFor();
  assert.ok(await tools.getByText("Check transcript",{exact:true}).isHidden());
  await button(tools,"Edit review").click();
  await tools.getByText("Check transcript",{exact:true}).waitFor();
  const assessment = tools.getByText("Azure assessment details",{exact:true});
  await assessment.click();
  await tools.getByText("82.5/100").waitFor();
  await assessment.click();
  assert.equal(await button(tools,"Load recording").count(),0);
  const goal = tools.getByLabel("Overall feedback and practice goal");
  assert.ok(await goal.isHidden());
  assert.equal(await tools.locator(".p1-goal p").textContent(),"Link your ideas and practise the last sound in jeans.");
  const answer=tools.getByLabel("Transcript",{exact:true}).first();
  await tools.getByRole("button",{name:/^Exclude awesome/}).click();
  await tools.getByText("Feedback may be out of date",{exact:true}).waitFor();
  await button(tools,"All (26)").click();
  await tools.getByRole("button",{name:/^Exclude comfortable/}).click();
  await tools.getByRole("button",{name:/^Restore comfortable/}).click();
  await tools.getByRole("button",{name:/^Exclude comfortable/}).click();
  await tools.getByText("24 included · 2 excluded").waitFor();
  await tools.locator(".draft-status[data-unsaved=true]").waitFor({state:"hidden"});
  await button(tools,"Speaking Assessment").click();
  await button(tools,"Open review").click();
  await tools.getByRole("button",{name:/^Restore awesome/}).waitFor();
  await tools.getByText("24 included · 2 excluded").waitFor();
  await answer.fill("Yes, I like fashion.");
  await button(tools,"Edit").click();
  await tools.getByLabel("Lexical resource",{exact:true}).fill("Use the word linen.");
  await button(tools,"Done").click();
  await tools.getByText("Use the word linen.",{exact:true}).first().waitFor();
  await button(tools,"Regenerate feedback").click();
  await tools.getByText("Review your saved comments",{exact:true}).waitFor();
  await assessment.click();
  await tools.getByText("82.5/100").waitFor();
  await assessment.click();
  await button(tools,"Edit").click();
  assert.equal(await goal.inputValue(),"Describe a shirt using the word linen.");
  assert.equal(await answer.inputValue(),"Yes, I like fashion.");
  await tools.getByText("Answer note and transcript tools",{exact:true}).first().click();
  assert.equal(await tools.getByLabel("Feedback on this answer").first().inputValue(),"Explain what you like.");
  assert.equal(await tools.getByLabel("Pronunciation",{exact:true}).inputValue(),"Practise saying a short sentence clearly.");
  await button(tools,"Done").click();
  await tools.getByText("Answer note and transcript tools",{exact:true}).first().click();
  assert.ok(checks.length>=2 && checks.every(r=>r.cached_only));
  for (const width of [320,768,1280]) {
    await page.setViewportSize({width,height:900});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth));
    await capture("automatic-"+width,".p1-title");
  }
  assert.deepEqual(errors,[]);
  console.log("Part 1 upload, cutoff, automatic review, regeneration and phone layout passed");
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
  // Part 3 still uses the original teacher-initiated assessment workflow.
  for (const n of [2,1,3]) {
    await tools.getByRole("button",{name:new RegExp("Speaking Part "+n)}).click();
    await tools.getByLabel(n===2?"Cue card":"Exercise questions").waitFor();
    assert.equal(await tools.getByLabel("Student").count(),0);
    if(n!==3) await speaking.click();
  }
  await tools.getByLabel("Exercise title").fill("Synthetic sample");
  await tools.getByLabel("Exercise questions").fill("Are you interested in fashion?\nWhat clothes do you wear?");
  await tools.locator('input[type="file"]').setInputFiles({name:"test.wav",mimeType:"audio/wav",buffer:Buffer.from(wav)});
  const simple = tools.getByLabel("Use simple English for feedback (A2)");
  assert.equal(await simple.isChecked(),false);
  await tools.getByText("See an example").click();
  await tools.getByText(/Expand your answer/).waitFor();
  await simple.check();
  await tools.getByText(/Say what you like/).waitFor();
  const folderDialog=tools.locator(".folder-dialog");
  const createFolder=async name=>{
    await button(tools,"New folder").click();
    await folderDialog.getByLabel("Folder name").fill(name);
    await button(folderDialog,"Create folder").click();
    await folderDialog.waitFor({state:"hidden"});
  };
  await createFolder("Phuoc");
  assert.equal(await tools.locator(".folder-picker option:checked").innerText(),"Phuoc");
  assert.equal(await tools.getByLabel("Exercise title").inputValue(),"Synthetic sample");
  assert.ok(await simple.isChecked());
  await checkWidth("setup");
  await button(tools,"Save private preview").click();
  await tools.locator(".voice-editor").waitFor();
  await tools.getByText(/Draft restored/).waitFor();
  const style=tools.locator(".voice-editor .feedback-style");
  await style.getByText("Feedback style · Simple English (A2)").waitFor();
  const goal=tools.getByLabel("Overall feedback and practice goal");
  const notes=tools.getByLabel("Feedback on this answer").first();
  await notes.fill("My own words.");
  const savedStyle=()=>t.waitForResponse(r=>r.url().includes("/drafts/transcriber/") && r.request().method()==="PUT" && r.ok());
  await button(style,"Change").click();
  assert.ok(await style.getByLabel("Standard English").isChecked());
  await button(style,"Preview rewritten feedback").click();
  await style.getByText("Explain your choice.").waitFor();
  assert.equal(await goal.inputValue(),"Add a reason.");
  const applyStyle=button(style,"Apply selected feedback");
  await style.getByLabel("Use rewrite for Answer 1").check();
  await notes.fill("My newer words.");
  await applyStyle.waitFor({state:"hidden"});
  await button(style,"Change").click();
  await button(style,"Preview rewritten feedback").click();
  await style.getByText("Explain your choice.").waitFor();
  await checkWidth("style");
  assert.ok(await applyStyle.isDisabled());
  await style.getByLabel("Use rewrite for Overall feedback").check();
  const applied=savedStyle();
  await applyStyle.click();
  await applied;
  assert.equal(await goal.inputValue(),"Explain your choice.");
  assert.equal(await notes.inputValue(),"My newer words.");
  await style.getByText("Feedback style · Standard English").waitFor();
  const timestamp=tools.getByLabel("Start in seconds (optional)").first();
  const timed=savedStyle();
  await timestamp.fill("2");
  await timed;
  await speaking.click();
  await button(tools,"Open review").click();
  await tools.getByText(/Draft restored/).waitFor();
  const undone=savedStyle();
  await button(style,"Undo feedback rewrite").click();
  await undone;
  assert.equal(await goal.inputValue(),"Add a reason.");
  assert.equal(await notes.inputValue(),"My newer words.");
  assert.equal(await timestamp.inputValue(),"2");
  await style.getByText("Feedback style · Simple English (A2)").waitFor();
  await button(tools,"Load recording").click();
  await tools.locator("audio").waitFor();
  await tools.locator(".pronunciation > summary").click();
  const start = tools.getByLabel("Start (seconds)");
  const end = tools.getByLabel("End (seconds)");
  const whole = button(tools, "Use whole recording");
  const play = button(tools, "Play selection");
  const audio = tools.locator("audio");
  await start.fill("1.25");
  await end.fill("148");
  await tools.getByText(/End is past the end/).waitFor();
  assert.ok(await play.isDisabled());
  assert.ok(await button(tools, "Check with Azure").isDisabled());
  await audio.evaluate(player => { player.currentTime = 5; });
  await whole.click();
  assert.equal(await start.inputValue(), "0");
  assert.equal(await end.inputValue(), "147.989");
  assert.equal(await audio.evaluate(player => player.currentTime), 5);
  assert.ok(await button(tools, "✓ Whole recording").isDisabled());
  assert.ok(!requests.some(url => url.endsWith("/pronunciation")));
  await tools.getByText("Selected · 2:27.989").waitFor();
  for (const width of [320, 375, 768, 1280]) {
    await t.setViewportSize({width, height:900});
    const controls = tools.locator(".clip-controls");
    assert.ok(await controls.evaluate(el => el.scrollWidth <= el.clientWidth));
    if (width === 1280) {
      const boxes = await Promise.all([button(tools,"Use current time for start"),
        button(tools,"Use current time for end"), play].map(b => b.boundingBox()));
      assert.ok(boxes.every(b => b.y + b.height/2 === boxes[0].y + boxes[0].height/2));
    }
    if (process.env.TEST_SCREENSHOTS && [375,1280].includes(width)) {
      await tools.locator(".pronunciation").screenshot({path:process.env.TEST_SCREENSHOTS + "/clip-" + width + ".png"});
    }
  }
  const panel = tools.locator(".pronunciation");
  const alert = panel.getByRole("alert").filter({hasText:"Pronunciation check failed"});
  const failOnce = (status, wait) => t.route("**/pronunciation", async route => {
    await wait;
    await route.fulfill({status, headers:{"Access-Control-Allow-Origin":"*"}});
  }, {times:1});
  await failOnce(422, editing);
  assert.equal(await unloadBlocked(t), false);
  await button(tools,"Check with Azure").click();
  try {
    await checkProgress(t, panel, tools);
  } finally {
    resume();
  }
  await alert.getByText(/Could not read speech from this clip/).waitFor();
  assert.equal(await unloadBlocked(t), false);
  assert.equal(await tools.locator(".check-progress:visible, .check-sticky:visible").count(), 0);
  await panel.locator("summary").click();
  await panel.locator("summary").getByText("Error").waitFor();
  await panel.locator("summary").click();
  await alert.waitFor();
  await end.fill("147");
  await alert.waitFor({state:"hidden"});
  await whole.click();
  await failOnce(502);
  await button(tools,"Check with Azure").click();
  await alert.getByText(/The Azure check couldn’t finish/).waitFor();
  assert.equal(await end.inputValue(), "147.989");
  assert.ok(await button(tools,"Check pauses with Praat").isEnabled());
  for (const width of [320, 375, 1280]) {
    await t.setViewportSize({width, height:900});
    assert.ok(await alert.evaluate(el => el.scrollWidth <= el.clientWidth));
    if (process.env.TEST_SCREENSHOTS && width !== 320) {
      await panel.screenshot({path:process.env.TEST_SCREENSHOTS + "/error-" + width + ".png"});
    }
  }
  const check = t.waitForRequest(req => req.url().endsWith("/pronunciation") && req.method()==="POST");
  await button(tools,"Check with Azure").click();
  const body = (await check).postDataJSON();
  assert.deepEqual([body.start_ms,body.end_ms], [0,147989]);
  assert.equal(body.background,true);
  const handedOff = panel.getByText(/You can leave now/);
  await handedOff.waitFor();
  assert.equal(await unloadBlocked(t),false);
  let submissions = 0;
  t.on("request",req=>{
    if (req.url().endsWith("/pronunciation") && req.method()==="POST" && req.postDataJSON().background) submissions++;
  });
  await speaking.click();
  const badge = tools.locator(".voice-summary .check-state");
  await badge.filter({hasText:"Checking pronunciation…"}).waitFor();
  await t.reload();
  await button(t,"Tools").click();
  await speaking.click();
  await button(tools,"Open review").click();
  await tools.getByText(/Draft restored/).waitFor();
  await panel.locator("summary").click();
  await handedOff.waitFor();
  assert.equal(await end.inputValue(),"147.989");
  assert.equal(await unloadBlocked(t),false);
  await button(tools,"Assess another recording").click();
  await badge.filter({hasText:"Checking pronunciation…"}).waitFor();
  await button(t,"Calendar").click();
  assert.ok((await fetch(api+"/test/finish-processing",{method:"POST"})).ok);
  const toast=t.locator(".check-toast");
  await toast.getByText(/Pronunciation assessment ready/).waitFor();
  await button(toast,"View results").click();
  await toast.waitFor({state:"hidden"});
  await tools.getByText(/Draft restored/).waitFor();
  await tools.getByText("82.5/100").waitFor();
  await panel.getByText("Whisper heard some").waitFor();
  assert.ok(await button(panel,"Replay awesome · 25.000–25.400 s").isDisabled());
  await button(panel,"All (26)").click();
  await checkSounds(t,panel.locator(".replay-list"));
  await button(panel,"Wording differs (1)").click();
  assert.equal(submissions,0);
  assert.equal(await panel.locator(".check-error").count(), 0);
  await tools.locator(".pronunciation > summary").click();
  const transcript=tools.getByLabel("Transcript",{exact:true}).first();
  assert.equal(await transcript.inputValue(),"A little.");
  const overall = tools.getByLabel("Overall feedback and practice goal");
  await button(tools,"Suggest update").click();
  await button(tools,"Use suggestion").click();
  assert.equal(await overall.inputValue(),suggestedOverall);
  const answer=tools.locator(".voice-card").filter({has: t.getByLabel("Transcript",{exact:true})}).first();
  const reminder=answer.getByText(/Transcript changed\./);
  await button(answer,"Paste transcript").click();
  await answer.getByLabel("Replacement transcript").fill("A little, yes.");
  assert.equal(await transcript.inputValue(),"A little.");
  await button(answer,"Replace transcript").click();
  await reminder.waitFor();
  await answer.getByText("View original transcript").click();
  await button(answer,"Restore this version").click();
  await reminder.waitFor({state:"hidden"});
  await button(answer,"Undo transcript change").click();
  await reminder.waitFor();
  const suggestAnswer=button(answer,"Suggest update for answer 1");
  let releaseSuggestion;
  const waiting=new Promise(resolve=>{ releaseSuggestion=resolve; });
  await t.route("**/overall",async route=>{
    await waiting;
    await route.fulfill({status:200,json:["Old advice."],headers:{"access-control-allow-origin":"*"}});
  },{times:1});
  const stale=t.waitForResponse(r=>r.url().endsWith("/overall") && r.request().method()==="POST");
  await suggestAnswer.click();
  await answer.getByText(/Drafting feedback from saved/).waitFor();
  await transcript.fill("I like fashion.");
  releaseSuggestion();
  await stale;
  await suggestAnswer.waitFor();
  assert.equal(await answer.getByText("Old advice.").count(),0);
  await transcript.fill("A little, yes.");
  await t.route("**/overall",route=>route.fulfill({
    status:502,headers:{"access-control-allow-origin":"*"}
  }),{times:1});
  await suggestAnswer.click();
  await button(answer,"Retry").click();
  await answer.getByText("Explain what you like.").waitFor();
  const previousNote="My newer words.";
  assert.equal(await notes.inputValue(),previousNote);
  await button(answer,"Keep mine").click();
  assert.equal(await notes.inputValue(),previousNote);
  await reminder.waitFor({state:"hidden"});
  await suggestAnswer.click();
  await button(answer,"Use suggestion").click();
  assert.equal(await notes.inputValue(),"Explain what you like.");
  await tools.getByLabel("Speaking",{exact:true}).check();
  await tools.locator(".criteria select").last().waitFor();
  for (const select of await tools.locator(".criteria select").all()) await select.selectOption("6.5");
  await button(tools,"View saved review").click();
  await tools.getByText("A little, yes.",{exact:true}).waitFor();
  await tools.locator(".estimate:visible").filter({hasText:"Speaking 6.5"}).waitFor();
  assert.equal(await tools.getByText(/Return feedback|for release|share them/).count(),0);
  await checkWidth("review");
  await button(tools,"Assess another recording").click();
  await badge.filter({hasText:"Pronunciation assessment ready"}).waitFor();
  await button(tools,"Open review").click();
  await tools.getByText(/Draft restored/).waitFor();
  assert.equal(await transcript.inputValue(),"A little, yes.");
  assert.equal(await overall.inputValue(),suggestedOverall);
  await button(tools,"Undo Answer 1 feedback update").click();
  assert.equal(await notes.inputValue(),previousNote);
  await button(tools,"Undo overall feedback update").click();
  assert.equal(await overall.inputValue(),"Add a reason.");
  await overall.fill("");
  await button(tools,"Suggest feedback").click();
  await button(tools,"Use suggestion").click();
  await button(tools,"Undo overall feedback update").waitFor();
  await overall.fill("My own goal.");
  await button(tools,"Undo overall feedback update").waitFor({state:"hidden"});
  await t.locator(".draft-status[data-unsaved=true]").waitFor({state:"hidden"});
  await t.route("**/overall", route => route.fulfill({
    status:429, headers:{"access-control-allow-origin":"*"}
  }), {times:1});
  await button(tools,"Suggest update").click();
  await tools.getByRole("alert").filter({hasText:"Daily suggestion limit reached"}).waitFor();
  assert.equal(await overall.inputValue(),"My own goal.");
  assert.ok(await overall.isEditable());
  assert.equal(await button(tools,"Suggest update").count(),0);
  // Leaving the review itself unmounts it. A late response must not
  // restore the warning or block the next action in Tools.
  await button(tools,"Load recording").click();
  await panel.locator("summary").click();
  await end.fill("120");
  let release;
  await failOnce(502, new Promise(resolve => { release = resolve; }));
  const pending = t.waitForRequest(req=>req.url().endsWith("/pronunciation") && req.method()==="POST");
  await button(tools,"Check with Azure").click();
  await pending;
  await speaking.click();
  await button(leaveDialog(t),"Leave anyway").click();
  await panel.waitFor({state:"detached"});
  assert.equal(await unloadBlocked(t), false);
  release();
  const history=tools.locator(".folder-browser");
  const location=name=>history.locator(".folder-rail button").filter({hasText:name});
  const options=history.locator(".folder-heading summary");
  await location("Phuoc").click();
  await history.getByRole("heading",{name:"Synthetic sample"}).waitFor();
  await checkWidth("folders");
  await tools.getByRole("button",{name:/Speaking Part 2/}).click();
  assert.equal(await tools.locator(".folder-picker option:checked").innerText(),"Phuoc");
  await speaking.click();
  await history.getByRole("heading",{name:"Phuoc"}).waitFor();
  await options.click();
  await button(history,"Rename folder").click();
  await folderDialog.getByLabel("Folder name").fill("Phuoc A");
  await button(folderDialog,"Save changes").click();
  await history.getByRole("heading",{name:"Phuoc A"}).waitFor();
  await history.locator("[draggable=true]").dragTo(location("Ungrouped"));
  await history.getByText("Moved 1 review to Ungrouped.").waitFor();
  await button(history,"Undo").click();
  await history.getByText("Move undone.").waitFor();
  await history.getByRole("heading",{name:"Synthetic sample"}).waitFor();
  await createFolder("Mai");
  await history.getByRole("heading",{name:"Mai"}).waitFor();
  await t.setViewportSize({width:320,height:900});
  await history.getByLabel("View folder").selectOption("-1");
  const search=history.getByLabel("Search reviews");
  await search.fill("phuoc a");
  await history.getByLabel("Filter by speaking part").selectOption("2");
  await history.getByText(/No matching reviews/).waitFor();
  await history.getByLabel("Filter by speaking part").selectOption("3");
  await history.getByRole("checkbox").check();
  await button(history,"Move selected").click();
  await folderDialog.getByLabel("Move to").selectOption({label:"Mai"});
  await button(folderDialog,"Move here").click();
  await history.getByText("Moved 1 review to Mai.").waitFor();
  await history.getByLabel("View folder").selectOption({label:"Mai (1)"});
  await options.click();
  await button(history,"Delete folder").click();
  const keep=folderDialog.getByLabel("Keep all reviews");
  assert.ok(await keep.isChecked());
  assert.ok(await button(folderDialog,"Cancel").evaluate(b=>b===document.activeElement));
  await folderDialog.getByLabel("Delete the folder and all reviews").check();
  await button(folderDialog,"Delete folder and 1 review").waitFor();
  await t.keyboard.press("Escape");
  await folderDialog.waitFor({state:"hidden"});
  if(!await button(history,"Delete folder").isVisible()) await options.click();
  await button(history,"Delete folder").click();
  assert.ok(await keep.isChecked());
  await button(folderDialog,"Delete folder only").click();
  await history.getByText("Folder deleted. Moved 1 review to Ungrouped.").waitFor();
  await history.getByLabel("View folder").selectOption({label:"Phuoc A (0)"});
  await options.click();
  await button(history,"Delete folder").click();
  await button(folderDialog,"Delete folder").click();
  await history.getByText("Folder deleted.",{exact:true}).waitFor();
  await button(history,"Move").click();
  await folderDialog.getByLabel("Folder name").fill("Phuoc A");
  await button(folderDialog,"Create folder and move").click();
  await history.getByText("Moved 1 review to Phuoc A.").waitFor();
  await button(history,"Undo").click();
  await history.getByText("Move undone.").waitFor();
  await button(history,"Move").click();
  await folderDialog.getByLabel("Move to").selectOption({label:"Phuoc A"});
  await button(folderDialog,"Move here").click();
  await history.getByText("Moved 1 review to Phuoc A.").waitFor();
  await history.locator(".voice-row summary").click();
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
  if(mode==="part-one") await checkPartOne();
  else if(mode==="tools") await checkTools();
  else if(mode==="notifications") await checkNotifications();
  else if(mode==="previews") await checkPreviewNotifications();
  else await checkClassroom();
} finally {
  await browser.close();
  server.close();
}

async function checkPreviewNotifications() {
  const page=await open(teacher);
  const toast=page.locator(".check-toast");
  const inbox=page.locator(".inbox");
  const goInbox=()=>page.locator(".mast-inner nav").getByRole("button",{name:/Inbox/}).click();
  await toast.getByText(/2 private previews · 1 ready, 1 failed/).waitFor();
  await button(toast,"View notifications").click();
  await inbox.getByText("2 unread").waitFor();
  await button(inbox,"Settings").click();
  const previews=inbox.getByLabel("Private preview processing");
  assert.ok(await previews.isChecked());
  await previews.uncheck();
  await button(inbox,"Save preferences").click();
  await inbox.getByText("0 unread").waitFor();
  assert.ok(await inbox.getByLabel("Pronunciation assessments").isChecked());
  await previews.check();
  await button(inbox,"Save preferences").click();
  await inbox.getByText("2 unread").waitFor();
  await button(inbox,"Notifications").click();
  await button(inbox,"Review and retry").click();
  const courseView=page.locator(".course-detail");
  await courseView.getByText("Private preview unavailable").waitFor();
  const retry=button(courseView,"Retry preview");
  await retry.waitFor();
  expectingPreviewRetry=true;
  await retry.click();
  assert.equal(expectingPreviewRetry,false);
  await courseView.getByText("Preparing your private preview…").waitFor();
  await button(page,"Calendar").click();
  assert.ok((await fetch(api+"/test/finish-processing",{method:"POST"})).ok);
  await toast.getByText(/Private preview ready/).waitFor();
  await button(toast,"Open preview").click();
  await courseView.getByText(/Draft restored/).waitFor();
  assert.equal(await courseView.getByLabel("Student transcript",{exact:true}).first().inputValue(),"A little.");
  assert.equal(await toast.count(),0);
  await goInbox();
  await inbox.getByText("1 unread").waitFor();
  assert.equal(await button(inbox,"Review and retry").count(),0);
  await button(inbox.locator(".alert-row.unread"),"Open preview").click();
  const tools=page.locator(".teacher-tools");
  await tools.getByText(/Draft restored/).waitFor();
  assert.equal(await tools.getByLabel("Transcript",{exact:true}).first().inputValue(),"A little.");
  await goInbox();
  await inbox.getByText("0 unread").waitFor();
  await page.reload();
  await goInbox();
  await inbox.getByText("0 unread").waitFor();
  await button(inbox,"Open preview").first().waitFor();
  assert.equal(await button(inbox,"Open preview").count(),2);
  assert.equal(await toast.count(),0);
  assert.deepEqual(errors,[]);
  console.log("Private preview grouping, settings, retry and links to course and Tools drafts passed");
}

async function checkNotifications() {
  const page=await open(teacher);
  const toast=page.locator(".check-toast");
  const inbox=page.locator(".inbox");
  const goInbox=()=>page.locator(".mast-inner nav").getByRole("button",{name:/Inbox/}).click();
  await toast.getByText(/1 ready, 1 failed/).waitFor();
  assert.equal(await toast.count(),1);
  for (const width of [320,1280]) {
    await page.setViewportSize({width,height:800});
    assert.ok(await toast.evaluate(el=>el.scrollWidth<=el.clientWidth && el.getBoundingClientRect().right<=innerWidth));
    if(process.env.TEST_SCREENSHOTS) await toast.screenshot({path:process.env.TEST_SCREENSHOTS+"/notice-"+width+".png"});
  }
  await button(toast,"View notifications").click();
  await inbox.getByText("2 unread").waitFor();
  await toast.waitFor({state:"hidden"});
  await button(inbox,"Settings").click();
  const preference=inbox.getByLabel("Pronunciation assessments");
  assert.ok(await preference.isChecked());
  await preference.uncheck();
  await button(inbox,"Save preferences").click();
  await inbox.getByText("0 unread").waitFor();
  await preference.check();
  await button(inbox,"Save preferences").click();
  await inbox.getByText("2 unread").waitFor();
  await button(inbox,"Notifications").click();
  await button(inbox,"View results").click();
  await page.getByText("82.5/100").waitFor();
  assert.equal(await page.locator(".course-detail .pronunciation[open]").count(),1);
  await goInbox();
  await inbox.getByText("1 unread").waitFor();
  // A deep link must respect work held in another mounted tool.
  await button(page,"Tools").click();
  const tools=page.locator(".teacher-tools");
  await tools.getByRole("button",{name:/Speaking Assessment/}).click();
  await tools.getByRole("button",{name:/Speaking Part 1/}).click();
  const title=tools.getByLabel("Exercise title");
  await title.fill("Unfinished review");
  await goInbox();
  expectingDraftWarning=true;
  await button(inbox,"Review and retry").click();
  assert.equal(expectingDraftWarning,false);
  await inbox.getByText("1 unread").waitFor();
  await button(page,"Tools").click();
  assert.equal(await title.inputValue(),"Unfinished review");
  await title.fill("");
  await goInbox();
  await button(inbox,"Review and retry").click();
  await page.locator(".teacher-tools .check-error").getByText(/usage limit/).waitFor();
  await goInbox();
  await inbox.getByText("0 unread").waitFor();
  await page.reload();
  await goInbox();
  await inbox.getByText("0 unread").waitFor();
  await button(inbox,"View results").waitFor();
  assert.equal(await toast.count(),0);
  // A failed retry on the same review has its own identity and dismissing
  // its toast must leave an unread Inbox item, including after reload.
  const headers={Authorization:"Bearer "+teacher,"Content-Type":"application/json"};
  const {alerts}=await (await fetch(api+"/api/inbox",{headers})).json();
  const failed=alerts.find(a=>a.failed);
  const retry=api+"/api/tools/transcriber/"+failed.review_id+"/pronunciation";
  const request=await fetch(retry,{method:"POST",headers,body:JSON.stringify({background:true,start_ms:0,end_ms:1000,attempts:0})});
  assert.equal(request.status,202);
  await page.reload();
  await button(toast,"Review and retry").waitFor();
  await button(toast,"Dismiss pronunciation notification").press("Enter");
  await toast.waitFor({state:"hidden"});
  await page.reload();
  await goInbox();
  await inbox.getByText("1 unread").waitFor();
  assert.equal(await toast.count(),0);
  assert.deepEqual(errors,[]);
  console.log("Grouped notifications, preferences, private and course links, read receipts and reload passed");
}

async function checkClassroom() {
  const t=await open(teacher);
  const diagnostics=[];
  t.on("console", msg=>{
    if (msg.type()==="warning" && msg.text().includes("groq_pronunciation")) diagnostics.push(msg.text());
  });
  // Background tabs pause preview polling. A manual check can also come
  // back while the mock preview is still being prepared.
  const panel=t.locator(".pronunciation > summary");
  const checkStatus=button(t,"Check status");
  await panel.or(checkStatus).first().waitFor();
  for (let i=0; i<5 && await checkStatus.isVisible(); i++) {
    await checkStatus.click();
    try {
      await panel.waitFor({timeout:1000});
      break;
    } catch (err) {
      if (!(err instanceof playwrightErrors.TimeoutError)) throw err;
      if (await t.getByText("Private preview unavailable").isVisible()) throw new Error("Mock preview failed");
    }
  }
  await panel.click();
  const end=t.getByLabel("End (seconds)");
  const guidance = t.locator("#clip-guidance");
  const azure = button(t, "Check with Azure");
  const praat = button(t, "Check pauses with Praat");
  const whole = button(t, "Use whole recording");
  await azure.waitFor();
  assert.ok(await whole.isDisabled());
  assert.equal(await t.getByRole("button",{name:/Azure permission|Refresh permission/}).count(),0);
  await end.fill("72");
  assert.ok(await azure.isDisabled());
  await guidance.getByText(/choose “Load recording” above/).waitFor();
  await button(t,"Load recording").click();
  await guidance.waitFor({state:"hidden"});
  assert.ok(await azure.isEnabled());
  assert.equal(await whole.isDisabled(), mode === "edit");
  await end.fill("180.001");
  await guidance.getByText(/exceeds 3 minutes/).waitFor();
  assert.ok(await azure.isDisabled());
  assert.ok(await button(t, "Play selection").isDisabled());
  await end.fill("0.5");
  await guidance.getByText(/at least 1 second/).waitFor();
  if (mode === "edit") await end.fill("180");
  else await whole.click();
  assert.equal(await end.inputValue(), "180");
  await button(t,"Play selection").click();
  assert.equal(await praat.count(), 0);
  const pronunciation=t.getByLabel("Pronunciation",{exact:true});
  const fluency=t.getByLabel("Fluency and coherence",{exact:true});
  const lexical=t.getByLabel("Lexical resource",{exact:true});
  const grammar=t.getByLabel("Grammatical range and accuracy",{exact:true});
  const reviewed=t.getByLabel(/I checked the transcript and feedback/);
  const style=t.locator(".voice-editor .feedback-style");
  if(mode==="auto"){
    await reviewed.check();
    await button(style,"Change").click();
    await button(style,"Preview rewritten feedback").click();
    await style.getByText("Say why.").waitFor();
    await button(style,"Keep current feedback").click();
    assert.ok(await reviewed.isChecked());
    await button(style,"Change").click();
    await button(style,"Preview rewritten feedback").click();
    await button(style,"Select all changes").click();
    await button(style,"Apply selected feedback").click();
    assert.equal(await reviewed.isChecked(),false);
    assert.equal(await lexical.inputValue(),"Say what your clothes are made of.");
    await button(style,"Undo feedback rewrite").click();
    await style.getByText("Feedback style · Standard English").waitFor();
    assert.equal(await lexical.inputValue(),"Name a fabric.");
    await t.locator(".draft-status[data-unsaved=true]").waitFor({state:"hidden"});
  }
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
    const dialog = leaveDialog(t);
    await button(t,"Back to reviews").click();
    await button(dialog,"Stay on this page").click();
    await button(t,"Lessons").click();
    await button(dialog,"Stay on this page").click();
    await pronunciation.fill(teacherText);
    await button(t, "All courses").click();
    await dialog.waitFor();
    resume();
    await dialog.waitFor({state:"hidden"});
    await t.locator(".check-progress").waitFor({state:"hidden"});
  }
  const replayList=t.locator(".replay-list");
  await replayList.waitFor();
  if (manual) {
    assert.equal(await replayList.locator(".word-filters").count(),0);
  } else {
    await replayList.getByText("Whisper heard some").waitFor();
    assert.equal(await replayList.locator(".speech-word").count(),1);
    assert.equal(await button(replayList,"Wording differs (1)").getAttribute("aria-pressed"),"true");
    const soundToggle=replayList.locator(".sound-details > summary");
    await soundToggle.click();
    await replayList.getByText(/Check the wording first/).waitFor();
    assert.equal(await replayList.locator(".sound-options [aria-pressed=true]").count(),0);
    await soundToggle.click();
    await button(replayList,"Replay awesome · 25.000–25.400 s").click();
    assert.ok(await t.locator("audio").first().evaluate(player=>player.currentTime>=23 && player.currentTime<27));
    for (const width of [320,375,1280]) {
      await t.setViewportSize({width,height:900});
      assert.ok(await replayList.evaluate(el=>el.scrollWidth<=el.clientWidth));
      const evidence=replayList.locator(".word-comparison");
      assert.ok(await evidence.isVisible());
      if (width <= 375) {
        const panelBox=await replayList.boundingBox();
        const comparisonBox=await evidence.boundingBox();
        assert.ok(comparisonBox.width >= panelBox.width * 0.9, "Phone comparison needs full row width");
        assert.ok(comparisonBox.height < 130, "Recognition sources should wrap as phrases");
      }
      if(process.env.TEST_SCREENSHOTS && mode==="edit") {
        await replayList.screenshot({path:process.env.TEST_SCREENSHOTS+"/words-"+width+".png"});
      }
    }
    await button(replayList,"All (26)").click();
  }
  await t.getByRole("button",{name:/^Replay comfortable · 0\.10/}).waitFor();
  await checkSounds(t,replayList);
  assert.equal(await praat.count(), 0);
  await t.getByText("82.5/100").waitFor();
  await t.getByText("76/100").waitFor();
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
  if (mode==="auto") {
    const transcripts=t.getByLabel("Student transcript",{exact:true});
    const notes=t.getByLabel("Feedback on this answer",{exact:true});
    const batch=t.locator(".transcript-batch");
    await reviewed.check();
    await transcripts.first().fill("Yes, I like fashion.");
    assert.equal(await reviewed.isChecked(),false);
    // Only the corrected answer starts selected. IELTS comments can
    // use both transcripts as evidence without reviewing either note.
    assert.equal(await transcripts.last().inputValue(),"I wear jeans.");
    await button(batch,"Review feedback updates").click();
    const firstAnswer=batch.getByLabel("Answer 1",{exact:true});
    const secondAnswer=batch.getByLabel("Answer 2",{exact:true});
    assert.ok(await firstAnswer.isChecked());
    assert.ok(await secondAnswer.isEnabled());
    assert.equal(await secondAnswer.isChecked(),false);
    await firstAnswer.uncheck();
    await batch.getByLabel("Lexical resource").check();
    await button(batch,"Preview feedback updates").click();
    await batch.getByText(/Answer reminders will stay/).waitFor();
    await button(batch,"Keep current IELTS comments").click();
    await batch.getByText(/Transcript changed for answer 1/).waitFor();
    assert.equal(await lexical.inputValue(),"Name a fabric.");
    assert.equal(await notes.first().inputValue(),"Give a reason.");
    await transcripts.last().fill("I wear jeans every day.");
    await batch.getByText(/2 transcripts changed/).waitFor();
    await button(batch,"Review feedback updates").click();
    assert.ok(await firstAnswer.isChecked());
    assert.ok(await secondAnswer.isChecked());
    await batch.getByLabel(/organization only/).check();
    await batch.getByLabel("Lexical resource").check();
    await batch.getByLabel("Review overall feedback next").check();
    await button(batch,"Preview feedback updates").click();
    await batch.getByLabel("Use update for Answer 2").waitFor();
    assert.ok(await button(batch,"Apply selected updates").isDisabled());
    await button(batch,"Select all updates").click();
    await batch.getByLabel("Use update for Answer 2").uncheck();
    await t.setViewportSize({width:320,height:900});
    assert.ok(await batch.evaluate(el=>el.scrollWidth<=el.clientWidth));
    if(process.env.TEST_SCREENSHOTS) await batch.screenshot({path:process.env.TEST_SCREENSHOTS+"/transcript-batch.png"});
    await t.setViewportSize({width:1280,height:900});
    await button(batch,"Apply selected updates").click();
    assert.equal(await notes.first().inputValue(),"Explain what you like.");
    assert.equal(await notes.last().inputValue(),"Name an occasion.");
    assert.equal(await fluency.inputValue(),"Link ideas with because. Practise pausing between phrases.");
    assert.equal(await pronunciation.inputValue(),updated);
    assert.equal(await lexical.inputValue(),"Try a word for colour.");
    await batch.getByText(/Transcript changed for answer 2/).waitFor();
    await button(t,"Undo Lexical resource feedback update").click();
    await button(t,"Undo organization feedback update").click();
    assert.equal(await fluency.inputValue(),"Connect the two ideas. Practise pausing between phrases.");
    await checkOverall(t, reviewed);
  }
  if (manual) assert.equal(await button(t,"Suggest update").count(),0);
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
  await t.locator(".pronunciation > summary").click();
  assert.equal(await end.inputValue(),"180");
  if (mode==="auto") {
    const field=t.getByLabel("Overall feedback (required)");
    await button(t,"Undo overall feedback update").click();
    assert.equal(await field.inputValue(),"Teacher’s revised goal.");
    await t.getByText(/IELTS comments changed/).waitFor();
  }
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
    await action(/^Exclude awesome/).click();
    await action("All (26)").click();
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
    await action(/^Restore awesome/).waitFor();
    await action("Wording differs (1)").click();
    await t.getByText("1 difference",{exact:true}).waitFor();
    assert.equal(await list.locator(".speech-word").count(),1);
    await action(/^Restore awesome/).click();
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
    await action(/^Restore awesome/).waitFor();
    await action("All (26)").click();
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
  const limit = t.getByRole("alert").filter({hasText:/service is busy or its usage limit was reached/});
  await limit.waitFor();
  await praat.click();
  await limit.waitFor({state:"hidden"});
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
