const {chromium}=require("playwright");
const assert=require("node:assert/strict");
const {readFileSync}=require("node:fs");
const {join}=require("node:path");
const link=readFileSync(0,"utf8");
let browser,page;
const failures=[];
async function main(){
  browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM||undefined});
  page=await browser.newPage({viewport:{width:1360,height:890},reducedMotion:"reduce"});
  page.setDefaultTimeout(9000);
  page.on("pageerror",e=>failures.push(e.message));
  let saves=0;
  await page.route("**/*",route=>{
    const req=route.request(), u=new URL(req.url());
    if(u.origin!==new URL(link).origin){failures.push("outside");return route.abort();}
    if(u.pathname==="/api/settings/provider/save")saves++;
    return route.continue();
  });
  const shot=async name=>{
    if(process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,name+".png")});
  };
  await page.goto(link,{waitUntil:"domcontentloaded"});
  await page.waitForSelector("#sse-dot.connected");
  await page.click("#btn-settings");
  await page.click("#local-setup summary");
  assert(!await page.isVisible("#local-command"));
  for(const invalid of ["a b","<button>","A;B","--help","$(test)"]){
    await page.fill("#local-alias",invalid);
    assert(!await page.isVisible("#local-command"));
  }
  await page.fill("#local-alias","yerel-0.5b");
  await page.fill("#local-port","80");
  assert(!await page.isVisible("#local-command"));
  await page.fill("#local-port","18181");
  await page.selectOption("#local-kind","bge_m3");
  assert(!await page.isVisible("#local-fill"));
  assert((await page.textContent("#local-command")).includes("--kind bge_m3"));
  await page.selectOption("#local-kind","chat");
  await page.selectOption("#local-context","512");
  await page.fill("#local-idle","10");
  assert((await page.textContent("#local-command")).endsWith("--alias yerel-0.5b --kind chat --port 18181 --context 512 --idle-seconds 10"));
  await page.locator("#local-setup").scrollIntoViewIfNeeded();
  await shot("low-ram");
  await page.setViewportSize({width:390,height:830});
  await page.locator("#local-fill").scrollIntoViewIfNeeded();
  await shot("low-ram-small");
  for (const selector of ["#local-setup","#local-command","#modal-settings .modal-body"]) {
    assert(await page.locator(selector).evaluate(el=>el.scrollWidth<=el.clientWidth+1),selector);
  }
  for(const width of [320,390,540]) {
    await page.setViewportSize({width,height:830});
    await page.locator("#f-base-url").scrollIntoViewIfNeeded();
    const fits=await page.locator("#f-provider-id").evaluate(el=>{
      const group=el.closest(".form-grid");
      const rows=[...group.querySelectorAll(":scope > .field")].filter(f=>f.offsetHeight).map(f=>f.getBoundingClientRect());
      return rows.length>5 && rows.every((r,i)=>r.width>150 && (!i || r.top>=rows[i-1].bottom))
        && group.scrollWidth<=group.clientWidth+1;
    });
    assert(fits,"provider fields overlap or overflow at "+width);
    if(width===390)await shot("settings-small");
  }
  await page.setViewportSize({width:1360,height:890});
  await page.click("#local-fill");
  assert.equal(await page.inputValue("#f-model"),"yerel-0.5b");
  assert.equal(await page.inputValue("#f-context"),"512");
  assert.equal(await page.inputValue("#f-output"),"128");
  assert.equal(await page.inputValue("#f-base-url"),"http://127.0.0.1:18181/v1");
  assert.equal(await page.inputValue("#f-cred-mode"),"none");
  assert(!await page.isChecked("#pref-api-consent"));
  assert.equal(saves,0);
  await page.click("#btn-save-provider");
  await page.locator(".provider-row.active").filter({hasText:"yerel-0.5b"}).waitFor();
  assert.equal(saves,1);
  assert(!await page.isChecked("#pref-api-consent"));
  assert.deepEqual(failures,[]);
  console.log(JSON.stringify({settings_saved_once:true,manual_only:true,no_automatic_consent:true,
    invalid_inputs_hidden:true,desktop_and_mobile:true,external_requests:0}));
}
main().catch(async e=>{
  if(page && process.env.STUDIO_SHOTS)await page.screenshot({path:join(process.env.STUDIO_SHOTS,"setup-error.png")}).catch(()=>{});
  console.error(e.message.replace(/[a-f0-9]{64}/g,"..."),failures);
  process.exitCode=1;
}).finally(async()=>{if(browser)await browser.close();});
