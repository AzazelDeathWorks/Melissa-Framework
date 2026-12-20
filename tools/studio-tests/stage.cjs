// Launched by the ignored Rust browser test against a disposable test fixture.
// The private host URL stays in the pipe, never in logs or command arguments.
const { chromium } = require("playwright");
const { readFileSync } = require("node:fs");
const assert = require("node:assert/strict");
const fixture = JSON.parse(readFileSync(0, "utf8"));
const onDisk = () => readFileSync(fixture.path, "utf8");
(async () => {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CHROMIUM || undefined});
  try {
    const page = await browser.newPage({viewport:{width:1440,height:900},reducedMotion:"reduce"});
    const errors = [];
    await page.route("**/*", route => {
      if (new URL(route.request().url()).origin === new URL(fixture.url).origin) return route.continue();
      errors.push("External request");
      return route.abort();
    });
    page.on("pageerror", e => errors.push(e.message));
    page.setDefaultTimeout(10000);
    await page.goto(fixture.url, {waitUntil:"domcontentloaded"});
    await page.locator('[data-tab="diff"]').click();
    await page.locator("#stage-preview").click();
    await page.locator("#stage-commit").waitFor();
    assert.equal(await page.locator(".stage-before").textContent(),fixture.original);
    assert.equal(await page.locator(".stage-after").textContent(),fixture.edit);
    await page.locator("#stage-cancel").click();
    assert.equal(onDisk(),fixture.original);
    await page.locator("#stage-preview").click();
    await page.locator("#stage-commit").click();
    await page.locator("#stage-preview").filter({hasText:"Geri almayı incele"}).waitFor();
    assert.equal(onDisk(),fixture.edit);
    await page.locator("#stage-cleanup").click();
    await page.locator("#stage-commit").filter({hasText:"Kopyayı kalıcı sil"}).click();
    await page.locator(".stage-card").waitFor();
    await page.locator("#stage-preview").waitFor();
    await page.locator("#stage-cleanup").waitFor({state:"detached"});
    assert.equal(onDisk(),fixture.edit);
    await page.reload({waitUntil:"domcontentloaded"});
    await page.locator("#stage-preview").click();
    await page.locator("#stage-commit").waitFor();
    assert.equal(await page.locator(".stage-before").textContent(),fixture.edit);
    assert.equal(await page.locator(".stage-after").textContent(),fixture.original);
    await page.locator("#stage-commit").click();
    await page.locator(".stage-card").filter({hasText:"Aktarım geri alındı"}).waitFor();
    assert.equal(onDisk(),fixture.original);
    assert.deepEqual(errors,[]);
  } finally {
    await browser.close();
  }
})().catch(e=>{console.error(String(e.message).replace(/#token=[a-f0-9]+/g,""));process.exitCode=1;});
