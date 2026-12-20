/** Browser + second-process CLI contract. No provider, no user home. */
const { chromium } = require("playwright");
const { spawn, execFileSync } = require("node:child_process");
const { once } = require("node:events");
const { createInterface } = require("node:readline");
const { mkdtempSync, mkdirSync, writeFileSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { resolve, join } = require("node:path");
const assert = require("node:assert/strict");

const binary = process.env.MELISSA_BIN || resolve(__dirname, "../../target/debug",
  process.platform === "win32" ? "melissa.exe" : "melissa");
const root = mkdtempSync(join(tmpdir(),"melissa-agents-"));
const home = join(root,"state"), workspace = join(root,"Takvim");
mkdirSync(workspace);
const file = join(workspace,"takvim.rs");
writeFileSync(file,"// Ayları sırala\n// Aralık filtresini denetle\n");
writeFileSync(join(workspace,".env"),"Aralık=hidden");
const cli = req => JSON.parse(execFileSync(binary, ["--home",home,"--json","agents",
  ...(req ? ["--stdin"] : []),"--workspace",workspace],
  {input: req && JSON.stringify(req),encoding:"utf8",timeout:8000}));
const host = spawn(binary,["--home",home,"gui","--no-open","--workspace",workspace],
  {stdio:["ignore","pipe","pipe"]});
const lines = createInterface({input:host.stdout});
const exit = once(host,"exit");
let browser, page, session;
const errors = [];
const permitted=new Set();

async function main() {
  const [line] = await Promise.race([once(lines,"line"), exit.then(()=>{throw Error("Early exit")}),
    new Promise((_,reject)=>setTimeout(()=>reject(Error("Startup timed out")),12000).unref())]);
  session=new URL(line.match(/http:\/\/127\.0\.0\.1:\d+\/#token=[0-9a-f]+/)[0]);
  permitted.add(session.origin);
  browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM||undefined});
  page=await browser.newPage({viewport:{width:1360,height:840},reducedMotion:"reduce"});
  page.setDefaultTimeout(6500);
  page.on("pageerror", e=>errors.push(e.message));
  await page.route("**/*", route=>{
    if(permitted.has(new URL(route.request().url()).origin)) return route.continue();
    errors.push("Outbound request");return route.abort();
  });
  const text=(sel,s)=>page.locator(sel).filter({hasText:s}).first().waitFor();
  const shot=async name=>{
    if(process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,name+".png")});
  };
  await page.goto(session.href,{waitUntil:"domcontentloaded"});
  await page.waitForSelector("#sse-dot.connected");
  const forbidden=await page.evaluate(()=>fetch("/api/agents",{method:"POST",body:'{"action":"list"}'}).then(r=>r.status));
  assert.equal(forbidden,401);
  await page.click("#btn-agents");
  await page.waitForSelector("#agent-name");
  assert(await page.isDisabled("#agent-model"));
  await shot("agents-create");
  const create=async (name,life)=>{
    await page.fill("#agent-name",name);
    await page.selectOption("#agent-life",life);
    await page.click("#agent-save");
    await text("#agent-content h3",name);
  };
  await create("Sürüm takipçisi","0");
  await page.click("#agent-add");
  await create("Takvim <svg>","60");
  assert.equal(await page.locator("#agent-list strong svg").count(),0);
  page.once("dialog", d=>d.accept());
  await page.click("#agent-remove");
  await text("#agent-content h3","Sürüm takipçisi");
  await page.click("#agent-add");
  await create("Takvim asistanı","60");
  console.log("ok 1 - authenticated agent creation, persistent and temporary, escaped names");
  await page.fill("#agent-query","aralık");
  await page.click("#agent-go");
  await text(".agent-source","Aralık filtresini");
  await shot("agents-search");
  assert.equal(await page.locator(".agent-source").count(),1);
  await page.click(".agent-source");
  await text(".agent-result","2   // Aralık");
  const result=cli();
  assert.equal(result.jobs[0].result.hits[0].line,2);
  assert.equal(result.jobs[0].result.model_calls,0);
  console.log("ok 2 - offline search, exact line, secret excluded, second CLI reads same receipt");
  await page.fill("#agent-query","takvim");
  await page.selectOption("#agent-delay","60");
  await page.click("#agent-go");
  await text(".agent-receipt","Planlandı");
  await page.click("[data-handoff]");
  await text(".agent-receipt","Devralındı");
  await text("#agent-content h3","Sürüm takipçisi");
  await page.click("[data-cancel]");
  await text(".agent-receipt","İptal edildi");
  assert.equal(cli().agents[0].remaining,10);
  console.log("ok 3 - timer, handoff, cancellation and release of remaining budget");
  await page.keyboard.press("Escape");
  await page.waitForSelector("#agent-panel",{state:"hidden"});
  await page.reload({waitUntil:"domcontentloaded"});
  await page.waitForSelector("#sse-dot.connected");
  await page.click("#btn-agents");
  await page.locator("#agent-list .agent-choice").last().click();
  await text(".agent-source","Aralık");
  await page.setViewportSize({width:390,height:810});
  await shot("agents-small");
  writeFileSync(file,"// Başka metin\n");
  await page.click(".agent-source");
  await page.waitForSelector("#agent-alert.problem:not(:empty)");
  assert.equal(await page.locator(".agent-result").count(),0);
  await page.setViewportSize({width:390,height:810});
  await shot("agents-mobile");
  for(const id of ["#agent-panel","#agent-panel .agent-main","#agent-content"]) {
    assert(await page.locator(id).evaluate(el=>el.scrollWidth<=el.clientWidth+1),id);
  }
  console.log("ok 4 - persisted history, stale source refused, 390px layout");
  page.once("dialog", d=>d.accept());
  await page.click("#agent-remove");
  await text("#agent-content h3","Sürüm takipçisi");
  const v=cli();
  assert.equal(v.agents.length,1);
  assert.equal(v.jobs.length,1);
  assert.equal(v.jobs[0].status,"cancelled");
  // Scheduling via stdin avoids putting user input in the process list.
  const queued=cli({action:"change",project:v.project,revision:v.revision,operation:{
    kind:"run",agent:v.agents[0].id,query:"Başka",delay_seconds:2}});
  assert.equal(queued.jobs.at(-1).status,"waiting");
  assert.deepEqual(errors,[]);
  console.log("ok 5 - deletion and CLI scheduling, no external browser requests");
  const second=spawn(binary,["--home",home,"gui","--no-open","--workspace",workspace],
    {stdio:["ignore","pipe","pipe"]});
  const out=createInterface({input:second.stdout});
  try {
    const [started]=await once(out,"line");
    const link=new URL(started.match(/http:\/\/127\.0\.0\.1:\d+\/#token=[0-9a-f]+/)[0]);
    await page.setViewportSize({width:1360,height:840});
    permitted.add(link.origin);
    await page.goto(link.href,{waitUntil:"domcontentloaded"});
    await page.waitForSelector("#sse-dot.connected");
    await page.click("#btn-agents");
    await text(".agent-source","Başka metin");
    const finished=cli();
    assert.equal(finished.jobs.length,2);
    assert.equal(finished.jobs[1].id,queued.jobs[1].id);
    assert.equal(finished.agents[0].remaining,9);
    assert.deepEqual(errors,[]);
    await fetch(link.origin+"/api/shutdown",{method:"POST",headers:{"X-Melissa-Token":link.hash.slice(7)}});
    console.log("ok 6 - second service opens durable queue, timer completes once and refreshes live");
  } finally {
    out.close();
    if(second.exitCode===null)second.kill();
  }
}
main().catch(async e=>{
  if(page && process.env.STUDIO_SHOTS){
    await page.screenshot({path:join(process.env.STUDIO_SHOTS,"agents-failure.png")}).catch(()=>{});
  }
  console.error(e.message.replace(/[a-f0-9]{64}/g,"[redacted]"),errors);
  process.exitCode=1;
}).finally(async()=>{
  if(browser)await browser.close();
  if(session)await fetch(session.origin+"/api/shutdown",{method:"POST",headers:{"X-Melissa-Token":session.hash.slice(7)}}).catch(()=>{});
  if(host.exitCode===null)await Promise.race([exit,new Promise(r=>setTimeout(r,1500).unref())]);
  if(host.exitCode===null)host.kill();
  lines.close();
  rmSync(root,{recursive:true,force:true});
});
