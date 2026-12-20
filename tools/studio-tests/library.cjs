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
const root = mkdtempSync(join(tmpdir(),"melissa-library-"));
const home = join(root,"state"), workspace = join(root,"Takvim");
mkdirSync(workspace);
const file = join(workspace,"takvim.rs");
writeFileSync(file,"// Ayları sırala\n// Aralık filtresini denetle\n");
writeFileSync(join(workspace,".env"),"Aralık=hidden");
const cli = req => JSON.parse(execFileSync(binary, ["--home",home,"--json","library",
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
  const forbidden=await page.evaluate(()=>fetch("/api/library",{method:"POST",body:'{"action":"list"}'}).then(r=>r.status));
  assert.equal(forbidden,401);
  await page.click("#btn-library");
  await page.click("#library-start");
  await page.click("#library-web");
  assert(await page.isDisabled("#library-save"));
  await page.fill("#library-name","The Rust Book");
  await page.fill("#library-url","https://doc.rust-lang.org/book/ch01-01-installation.html");
  await page.check("#library-allow");
  assert(await page.isEnabled("#library-save"));
  await shot("library-web");
  await page.fill("#library-url","https://example.org/book/other.html");
  assert(await page.isDisabled("#library-save"));
  assert(!await page.isChecked("#library-allow"));
  await page.check("#library-allow");
  await page.click("#library-save");
  await page.waitForSelector("#library-alert.problem");
  assert(await page.isDisabled("#library-save"));
  assert.equal(cli().sources.length,0);
  console.log("ok 1 - auth, separate consent, reconsent on address edits, denied host");
  await page.click("#library-local");
  await page.fill("#library-name","Takvim rehberi");
  await page.fill("#library-version","v2.0.0");
  await page.fill("#library-body","Takvim yönergeleri\n\nAralık ayında yedekleme işlemi başlar.\nGeri yükleme için bir tarih seçin.");
  await page.click("#library-save");
  await text("#library-list","Takvim rehberi");
  const search=async q=>{
    await page.fill("#library-query",q);
    await page.click("#library-submit");
  };
  await search("backup v2.0.0");
  await text(".library-hit","Sözlük eşleşmesi");
  await page.click(".library-hit");
  await text("#library-content pre","Aralık ayında");
  await text("#library-content","Satır 3");
  assert.equal(cli().sources[0].version,"v2.0.0");
  await shot("library-reader");
  console.log("ok 2 - local import, bilingual retrieval, version, citation, CLI parity");
  await page.click("#library-add");
  await page.setInputFiles("#library-file",{name:"Aralık takvimi.html",mimeType:"text/html",
    buffer:Buffer.from("<p>Aralık ayının ilk iş gününü seçin.</p><script>fetch('https://invalid.example/')</script><p>&lt;img src=invalid&gt;</p>")});
  await page.waitForFunction(()=>document.getElementById("library-html").checked);
  await page.fill("#library-name","Plan <svg>");
  await page.click("#library-save");
  await text("#library-list","Plan <svg>");
  await page.check("#library-code");
  await search("Aralık");
  await page.waitForSelector(".library-file-hit");
  assert.equal(await page.locator(".library-hit").count(),2);
  assert.equal(await page.locator(".library-file-hit").count(),1);
  assert.equal(await page.locator("#library-content svg,#library-list svg").count(),0);
  await shot("library-search");
  await page.setViewportSize({width:390,height:810});
  await shot("library-mobile");
  for(const id of ["#library-panel","#library-main","#library-content"]) {
    assert(await page.locator(id).evaluate(el=>el.scrollWidth<=el.clientWidth+1),id);
  }
  await page.click(".library-file-hit");
  await text("#library-content pre","2   // Aralık");
  await page.locator("#library-list button").last().click();
  await text("#library-content pre","<img src=invalid>");
  assert.equal(await page.locator("#library-panel img").count(),0);
  assert(!(await page.textContent("#library-content pre")).includes("fetch"));
  console.log("ok 3 - HTML inert, source and code hits, secrets excluded, 390px layout");
  await page.setViewportSize({width:1360,height:840});
  await page.keyboard.press("Escape");
  await page.waitForFunction(()=>!document.getElementById("library-content").textContent);
  await page.reload({waitUntil:"domcontentloaded"});
  await page.waitForSelector("#sse-dot.connected");
  await page.click("#btn-library");
  await text("#library-list","Plan <svg>");
  await search("yedekleme");
  await page.waitForSelector(".library-hit");
  const v=cli();
  cli({action:"use",project:v.project,revision:v.revision,operation:{kind:"remove",id:v.sources[0].id}});
  await page.click(".library-hit");
  await text("#library-count","1 / 256");
  assert.equal(await page.locator("#library-content pre").count(),0);
  assert.equal(await page.locator(".library-hit").count(),0);
  await page.click("#library-list button");
  await page.click("#library-change");
  await page.fill("#library-body","Yeni belge metni");
  await page.click("#library-save");
  await text("#library-alert","kaydedildi");
  await search("Yeni");
  await text(".library-hit","Yeni belge metni");
  await page.click(".library-hit");
  page.once("dialog",d=>d.accept());
  await page.click("#library-remove");
  await text("#library-count","0 / 256");
  assert.equal(cli().sources.length,0);
  assert.deepEqual(errors,[]);
  console.log("ok 4 - persistence, stale citation blocked after external deletion, replace, remove, no outbound browser requests");
}
main().catch(async e=>{
  if(page && process.env.STUDIO_SHOTS){
    await page.screenshot({path:join(process.env.STUDIO_SHOTS,"library-failure.png")}).catch(()=>{});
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
