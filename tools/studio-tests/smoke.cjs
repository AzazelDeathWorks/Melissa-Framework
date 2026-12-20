/**
 * Browser regression for the compiled, self-hosted Studio. Only disposable
 * state and loopback endpoints are used. This never opens a user profile.
 */
const { chromium } = require("playwright");
const { spawn, execFileSync } = require("node:child_process");
const { once } = require("node:events");
const { createInterface } = require("node:readline");
const { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { resolve, join } = require("node:path");
const assert = require("node:assert/strict");

const binary = process.env.MELISSA_BIN || resolve(__dirname, "../../target/debug",
  process.platform === "win32" ? "melissa.exe" : "melissa");
const root = mkdtempSync(join(tmpdir(), "melissa-studio-"));
const home = join(root, "state");
const workspace = join(root, "Takvim", "Türkçe proje");
mkdirSync(workspace, {recursive: true});
const source = join(workspace, "tarih.txt");
writeFileSync(source, "Aralık\n");
writeFileSync(join(workspace,"Sürüm notları.md"), "# Aralık\nTarih filtresi Türkçe ay adlarını destekler.\n");
const cli = (...args) => JSON.parse(execFileSync(binary, ["--home", home, "--json", ...args],
  { encoding: "utf8", timeout: 15000 }));
const host = spawn(binary, ["--home", home, "gui", "--no-open", "--workspace", workspace],
  { stdio: ["ignore", "pipe", "pipe"] });
const exit = once(host, "exit");
const lines = createInterface({input: host.stdout});
const errors = [];
let browser;
let page;
let session;

async function main() {
  const [line] = await Promise.race([
    once(lines, "line"),
    exit.then(() => { throw Error("Local server exited early"); }),
    new Promise((_, reject) => setTimeout(() => reject(Error("GUI startup timeout")), 15000).unref())
  ]);
  const match = line.match(/http:\/\/127\.0\.0\.1:\d+\/#token=[0-9a-f]+/);
  if (!match) throw Error("Expected a local session URL");
  session = new URL(match[0]);
  const task = cli("task", "new", "--workspace", workspace, "--goal",
    "Tarih filtresinde <time> etiketini incele", "--profile", "melissa.code.implementer");
  const canonical = cli("task", "show", task.task_id);
  browser = await chromium.launch({headless: true, executablePath: process.env.CHROMIUM || undefined});
  const ctx = await browser.newContext({viewport: {width: 1440, height: 900}, reducedMotion: "reduce"});
  await ctx.route("**/*", route => {
    if (new URL(route.request().url()).origin === session.origin) return route.continue();
    errors.push("Unexpected outgoing request");
    return route.abort();
  });
  page = await ctx.newPage();
  page.on("pageerror", e => errors.push(e.message));
  page.setDefaultTimeout(7000);
  // Record the actual EventSource for controlled loss/ready event injection.
  await page.addInitScript(() => {
    window.EventSource = class extends EventSource {
      constructor(...args) { super(...args); window.testStream = this; }
    };
  });
  const visible = selector => page.locator(selector).waitFor({state: "visible"});
  const text = (selector, value) => page.locator(selector).filter({hasText: value}).first().waitFor();
  const hidden = selector => page.locator(selector).waitFor({state: "hidden"});
  const screenshot = name => process.env.STUDIO_SHOTS
    ? page.screenshot({path: join(process.env.STUDIO_SHOTS, name + ".png")}) : null;

  await page.goto(session.href, { waitUntil: "domcontentloaded" });
  await visible(".welcome-card");
  await visible("#sse-dot.connected");
  assert.equal(new URL(page.url()).hash, "");
  assert.equal(await page.locator("#task-count").textContent(), "1");
  await page.click('[data-view="tasks"]');
  await page.click(".task-inspect-btn");
  await text(".task-summary", task.task_id);
  await text(".task-summary", canonical.workspace);
  assert.equal(await page.locator(".task-summary h3 time").count(), 0);
  assert.equal(await page.locator(".task-row").count(), 1);
  await page.fill("#task-filter", "eşleşmeyen");
  await hidden(".task-row");
  await page.fill("#task-filter", "TARİH");
  await visible(".task-row");
  await page.fill("#task-filter", "");
  await page.click(".task-inspect-btn");
  await text(".task-summary", task.task_id);
  await screenshot("studio");
  console.log("ok 1 - CLI task identity, workspace, Turkish filter, escaped goal");
  // No fetch stub. The ready event must reload the new CLI state from disk.
  await page.evaluate(() => window.testStream.dispatchEvent(new Event("error")));
  await visible("#connection-warning");
  cli("task", "cancel", task.task_id);
  assert.equal(await page.locator(".task-cancel-btn").count(), 1);
  await page.evaluate(() => window.testStream.dispatchEvent(new Event("ready")));
  await hidden("#connection-warning");
  await text(".task-row", "İptal edildi");
  assert.equal(await page.locator(".task-row").count(), 1);
  assert.equal(await page.locator(".task-cancel-btn,.task-resume-btn").count(), 0);
  console.log("ok 2 - controlled reconnect refreshes actual cancelled task exactly once");

  await page.click('[data-view="files"]');
  await page.fill("#project-query", "TARİH filtresi");
  await page.click("#project-submit");
  await text(".search-result", "Sürüm notları.md · Satır 2");
  await page.click(".search-result");
  await text(".source-line.match code", "Türkçe ay adlarını destekler.");
  await screenshot("studio-search");
  await page.click("#btn-close-file");
  await page.click("#tree-back");
  await visible("[data-file='tarih.txt']");
  console.log("ok - local search opens the numbered line in a Unicode path without a model");
  await page.click("#btn-settings");
  for (const name of ["worker", "planner"]) {
    await page.fill("#f-provider-id", name);
    await page.fill("#f-base-url", "http://127.0.0.1:39901/v1");
    await page.selectOption("#f-cred-mode", "none");
    await page.fill("#f-model", name);
    await page.click("#btn-save-provider");
    await text("#model-label", name);
    await text(".provider-row.active", name);
  }
  assert.equal(await page.locator("#fusion-recommendation").isVisible(), false);
  assert.equal(await page.isChecked("#pref-api-consent"), false);
  await page.selectOption("#fusion-worker", {index: 1});
  await text("#fusion-preview", "worker");
  page.once("dialog", d => d.dismiss());
  await page.click("#fusion-apply");
  await text("#fusion-status", "Normal");
  page.once("dialog", d => d.accept());
  await page.click("#fusion-apply");
  await text("#fusion-status", "Etkin");
  await text("#model-label", "Fusion");
  await page.click('[data-close="modal-settings"]');
  console.log("ok 3 - explicit Fusion approval, no API consent or remote suggestion");
  const first = await page.locator(".conv-item.active").getAttribute("data-conv-id");
  await page.fill("#composer-input", "Önceki sohbetin taslağı");
  await page.click("#btn-new-chat");
  await page.waitForFunction(id => document.querySelector(".conv-item.active")?.dataset.convId !== id, first);
  assert.equal(await page.inputValue("#composer-input"), "");
  await page.locator('[data-conv-id="' + first + '"]').click();
  await page.waitForFunction(() => document.getElementById("composer-input").value === "Önceki sohbetin taslağı");
  await page.fill("#composer-input", "Gönderme izni yok");
  await page.click("#btn-send");
  await visible(".toast.error");
  assert.equal(await page.inputValue("#composer-input"), "Gönderme izni yok");
  console.log("ok 4 - immediate switch flushes draft and failed send preserves input");

  await page.setViewportSize({width: 390, height: 844});
  await hidden("#sidebar");
  await hidden("#inspector");
  await page.click("#btn-toggle-sidebar");
  await page.click('[data-view="tasks"]');
  await hidden("#sidebar");
  await visible("#inspector");
  await page.keyboard.press("Escape");
  await hidden("#inspector");
  assert.equal(await page.locator(".toast:visible").count() <= 1, true);
  const overflow = await page.evaluate(() => [".topbar", ".messages-scroll", ".composer-card"]
    .filter(s => document.querySelector(s).scrollWidth > document.querySelector(s).clientWidth + 1));
  assert.deepEqual(overflow, []);
  await page.reload({waitUntil: "domcontentloaded"});
  await text("#model-label", "Fusion");
  await hidden("#sidebar");
  await hidden("#inspector");
  await screenshot("studio-mobile");
  assert.equal(readFileSync(source, "utf8"), "Aralık\n");
  assert.deepEqual(errors, []);
  console.log("ok 5 - mobile panels, layout, session reload, unchanged project, no external calls");
}

main().catch(async e => {
  console.error(String(e.message).replace(/token=[0-9a-f]+/gi, "token=[hidden]"), errors);
  if (page && process.env.STUDIO_SHOTS) {
    await page.screenshot({path: join(process.env.STUDIO_SHOTS, "failure.png")}).catch(() => {});
  }
  process.exitCode = 1;
}).finally(async () => {
  await browser?.close();
  if (session && host.exitCode == null) {
    await fetch(new URL("/api/shutdown", session), {method: "POST", body: "{}",
      headers: {Origin: session.origin, "Content-Type":"application/json",
        "X-Melissa-Token": session.hash.slice(7)}, signal: AbortSignal.timeout(2000)}).catch(() => {});
  }
  if (host.exitCode == null) host.kill();
  await exit.catch(() => {});
  lines.close();
  rmSync(root, {recursive: true, force: true});
});
