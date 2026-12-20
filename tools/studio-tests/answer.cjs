const browserMemory=require("./browser_memory.cjs");
const {chromium}=require("playwright");
const {readFileSync}=require("node:fs");
const {join}=require("node:path");
const assert=require("node:assert/strict");
const url=readFileSync(0,"utf8");
const requests=[],errors=[];
let browser,page;
async function main(){
  browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM||undefined});
  page=await browser.newPage({viewport:{width:1360,height:870},reducedMotion:"reduce"});
  page.setDefaultTimeout(15000);
  page.on("pageerror",e=>errors.push(e.message));
  await page.route("**/*",route=>{
    const req=route.request(), address=new URL(req.url());
    if(address.origin!==new URL(url).origin){
      errors.push("outbound");
      return route.abort();
    }
    if(address.pathname==="/api/library" && req.postDataJSON()?.operation?.kind==="answer") {
      requests.push(req.postDataJSON().operation.request);
    }
    return route.continue();
  });
  const shot=async name=>{
    if(process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,name+".png")});
  };
  const text=(sel,s)=>page.locator(sel).filter({hasText:s}).first().waitFor();
  await page.goto(url,{waitUntil:"domcontentloaded"});
  await page.waitForSelector("#sse-dot.connected");
  await page.click("#btn-library");
  await text("#library-list","Dağıtım rehberi");
  await page.fill("#library-query","sürüm kodu");
  await page.click("#library-submit");
  await text(".library-hit","MENEKŞE");
  await page.click(".library-ask");
  await text("#library-question-form","studio-local-test");
  assert(await page.isDisabled("#library-answer-submit"));
  await page.check("#library-answer-grant");
  await page.fill("#library-question","Sürüm kodu nedir?");
  assert(!await page.isChecked("#library-answer-grant"));
  assert.equal(requests.length,0);
  await page.check("#library-answer-grant");
  await shot("answer-consent");
  await page.setViewportSize({width:390,height:820});
  await shot("answer-mobile");
  for(const sel of ["#library-panel","#library-main","#library-question-form"]){
    assert(await page.locator(sel).evaluate(el=>el.scrollWidth<=el.clientWidth+1),sel);
  }
  const before=browserMemory();
  await page.click("#library-answer-submit");
  await text("#library-answer-text","MENEKŞE-482");
  await text("#library-citation","Satır 3");
  await text("#library-citation mark","MENEKŞE-482");
  assert.equal(await page.locator("#library-citation code").textContent(),requests[0].excerpt);
  assert(!JSON.stringify(requests).includes("PRIVATE"));
  const after=browserMemory();
  await shot("answer-small");
  assert(await page.locator("#library-main").evaluate(el=>el.scrollWidth<=el.clientWidth+1));
  await page.setViewportSize({width:1360,height:870});
  await shot("answer");
  await page.click("#library-citation");
  await text("#library-content pre","MENEKŞE-482");
  await text("#library-content","Satır 3");
  await page.click("#library-close");
  await page.waitForFunction(()=>!document.getElementById("library-content").textContent);
  await page.click("#btn-library");
  await text("#library-list","Dağıtım rehberi");
  assert(!(await page.locator("#library-content").textContent()).includes("MENEKŞE"));
  assert.equal(requests.length,1);
  assert.deepEqual(errors,[]);
  console.log(JSON.stringify({chromium_before:before,chromium_after:after,answer_requests:requests.length,reconsent:true,
    reopened:true,answer_and_line_verified:true,reset_on_close:true,
    no_outbound_browser_requests:true,mobile_width:390}));
}
main().catch(async err=>{
  if(page && process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,"answer-error.png")}).catch(()=>{});
  console.error(err.message.replace(/[a-f0-9]{64}/g,"[redacted]"),errors);
  process.exitCode=1;
}).finally(async()=>{if(browser)await browser.close();});
