const {chromium}=require("playwright");
const {readFileSync}=require("node:fs");
const {join}=require("node:path");
const assert=require("node:assert/strict");
const {url,port,model}=JSON.parse(readFileSync(0,"utf8"));
const requests=[],errors=[];
let browser,page;
async function main(){
  browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM||undefined});
  page=await browser.newPage({viewport:{width:1360,height:870},reducedMotion:"reduce"});
  page.setDefaultTimeout(18000);
  page.on("pageerror", e=>errors.push(e.message));
  await page.route("**/*",route=>{
    const req=route.request(), address=new URL(req.url());
    if(address.origin!==new URL(url).origin){
      errors.push("outbound");
      return route.abort();
    }
    if(address.pathname==="/api/library" && req.postDataJSON()?.operation?.kind==="hybrid") {
      requests.push(req.postDataJSON().operation);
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
  await text("#library-list","Data protection");
  assert(!await page.isChecked("#library-dense"));
  const q="Yanlışlıkla sildiğim belgeleri nasıl geri getirebilirim?";
  await page.fill("#library-query",q);
  await page.click("#library-submit");
  await text("#library-content","eşleşme bulunamadı");
  assert.equal(requests.length,0);
  await page.check("#library-dense");
  assert(await page.isDisabled("#library-trust"));
  await page.selectOption("#library-format",model);
  await page.fill("#library-model",model);
  await page.fill("#library-port",String(port));
  await page.fill("#library-cutoff","0.3");
  await page.locator("#library-scope input").first().check();
  await page.check("#library-trust");
  await page.fill("#library-model","different");
  assert(!await page.isChecked("#library-trust"));
  await page.fill("#library-model",model);
  await page.check("#library-trust");
  await page.fill("#library-query","Yeni sorgu");
  assert(!await page.isChecked("#library-trust"));
  await page.fill("#library-query",q);
  await page.check("#library-trust");
  await shot("semantic-consent");
  await page.setViewportSize({width:390,height:810});
  await shot("semantic-small");
  for(const selector of ["#library-panel","#library-main","#library-embedding"]){
    assert(await page.locator(selector).evaluate(el=>el.scrollWidth<=el.clientWidth+1),selector);
  }
  await page.setViewportSize({width:1360,height:870});
  await page.click("#library-run-hybrid");
  await text(".library-summary","Vektörler hazırlandı");
  await text(".library-hit","Lost files");
  await text(".library-hit","Anlam eşleşmesi");
  await shot("semantic-search");
  await page.locator(".library-hit").first().click();
  await text("#library-content pre","Lost files");
  await text("#library-content","Satır 1");
  assert(!await page.isChecked("#library-dense"));
  await page.check("#library-dense");
  assert(!await page.isChecked("#library-trust"));
  await page.check("#library-trust");
  await page.click("#library-run-hybrid");
  await text(".library-summary","Bellekteki dizin");
  assert.equal(requests.length,2);
  for(const op of requests){
    assert.equal(op.embedding.sources.length,1);
    assert(op.embedding.allow_local && op.embedding.model===model && op.embedding.port===port);
  }
  assert.deepEqual(errors,[]);
  await page.click("#library-close");
  await page.waitForFunction(()=>!document.getElementById("library-scope").textContent);
  await page.click("#btn-library");
  assert(!await page.isChecked("#library-dense"));
  assert.equal(await page.inputValue("#library-model"),"");
  console.log(JSON.stringify({semantic_queries:requests.length,source_verified:true,model_explicit:true,
    scoped_and_cached:true,reset_on_close:true,no_outbound_browser_requests:true,mobile_width:390}));
}
main().catch(async err=>{
  if(page && process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,"semantic-error.png")}).catch(()=>{});
  console.error(err.message.replace(/[a-f0-9]{64}/g,"[redacted]"),errors);
  process.exitCode=1;
}).finally(async()=>{if(browser)await browser.close();});
