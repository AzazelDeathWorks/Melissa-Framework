// Child of local_model.py. The session token is read from stdin only.
const assert = require("node:assert/strict");
const { readFileSync, readdirSync } = require("node:fs");
const { join } = require("node:path");
const { chromium } = require("playwright");
const session = new URL(readFileSync(0,"utf8").trim());
assert.equal(session.hostname,"127.0.0.1");

// Sum PSS instead of counting shared Chromium pages more than once.
function browserMemory(){
  const nodes=[];
  for(const id of readdirSync("/proc").filter(d=>/^\d+$/.test(d))){
    try {
      const text=readFileSync("/proc/"+id+"/status","utf8");
      nodes.push({id:Number(id),parent:Number(text.match(/^PPid:\s+(\d+)/m)[1])});
    }catch{}
  }
  const family=new Set([process.pid]);
  for(let n=0;n!==family.size;){
    n=family.size;
    for(const child of nodes) if(family.has(child.parent))family.add(child.id);
  }
  family.delete(process.pid);
  let pss=0,measured=0;
  for(const id of family){
    try {
      const rollup=readFileSync("/proc/"+id+"/smaps_rollup","utf8");
      pss+=Number(rollup.match(/^Pss:\s+(\d+)/m)[1]);
      measured++;
    } catch {}
  }
  return {processes:family.size,measured,pss_kib:measured && measured===family.size?pss:null};
}

(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM||undefined});
  try {
    const page=await browser.newPage({viewport:{width:1360,height:840},reducedMotion:"reduce"});
    const errors=[];
    await page.route("**/*",route=>{
      if(new URL(route.request().url()).origin===session.origin)return route.continue();
      errors.push("outgoing");return route.abort();
    });
    page.on("pageerror",()=>errors.push("page error"));
    page.setDefaultTimeout(15000);
    await page.goto(session.href,{waitUntil:"domcontentloaded"});
    await page.waitForSelector("#sse-dot.connected");
    await page.click("#btn-agents");
    await page.locator(".agent-result").filter({hasText:"LARCH482"}).waitFor();
    await page.click("#agent-add");
    await page.fill("#agent-name","Proje rehberi");
    await page.check("#agent-model");
    await page.fill("#agent-tokens","64");
    await page.click("#agent-save");
    await page.locator("#agent-content h3").filter({hasText:"Proje rehberi"}).waitFor();
    await page.click("#agent-content summary");
    assert.equal(await page.inputValue("#agent-note"),"");
    await page.fill("#agent-note","Prefer short answers.");
    await page.click("#agent-note-form button");
    await page.locator("#agent-alert").filter({hasText:"kaydedildi"}).waitFor();
    await page.selectOption("#agent-mode","ask");
    await page.fill("#agent-question","What is the project code? Return only the code.");
    await page.fill("#agent-query","Project code");
    const before=browserMemory();
    await page.click("#agent-go");
    await page.locator(".agent-result").filter({hasText:"LARCH482"}).waitFor({timeout:60000});
    await page.locator(".agent-source").filter({hasText:"version.txt"}).waitFor();
    const after=browserMemory();
    if(process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,"agents-model.png")});
    await page.click(".agent-source");
    await page.locator("pre.agent-result").filter({hasText:"LARCH482"}).waitFor();
    assert.deepEqual(errors,[]);
    console.log(JSON.stringify({private_note_isolated:true,answer_and_line_verified:true,
      outside_browser_requests:errors.length,chromium_before:before,chromium_after:after}));
  }finally{await browser.close();}
})().catch(e=>{
  console.error(e.message.replace(/[a-f0-9]{64}/g,"[redacted]"));
  process.exitCode=1;
});
