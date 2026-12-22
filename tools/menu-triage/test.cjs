// Browser regression checks. The catalogue and browser storage are isolated from the user's.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { chromium } = require("playwright");

async function test(browser) {
  const context = await browser.newContext();
  const page = await context.newPage();
  const errors = [];
  page.setDefaultTimeout(5000);
  page.on("pageerror", error => errors.push(error.message));
  await context.route("**/*", route => {
    const name = new URL(route.request().url()).pathname.slice(1) || "index.html";
    if (!["index.html", "app.js", "style.css", "menus.js"].includes(name)) return route.abort();
    return route.fulfill({ path: path.join(__dirname, name) });
  });
  await page.goto("http://localhost/");
  const title = () => page.textContent("#title");
  const count = async () => parseInt(await page.textContent("#counter"),10);
  assert.equal(await title(), "Import files…");
  assert(await page.evaluate(() => entries.length === catalogue.size && entries.every(row =>
    row.path.length >= 2 && row.path.every(Boolean) && row.command)));
  const other = await context.newPage();
  await other.goto(page.url());
  const note = "Keep K, remove R, later L\n<test> 🦊";
  await page.fill("#notes",note);
  await page.keyboard.press("Escape");
  await page.keyboard.press("k");
  assert.equal(await count(),1);
  assert.equal(await title(),"Import folders");
  await other.click("#next");
  assert.match(await other.textContent("#warning"), /another tab/);
  await other.close();
  await page.reload();
  assert.equal(await title(),"Import folders");
  await page.click("#prev");
  assert.equal(await page.inputValue("#notes"), note);
  await page.click("#batch");
  await page.click('#details [data-choice="remove"]');
  assert.equal(await count(),await page.evaluate(() => entries.filter(row => row.path[0] === "file").length));
  await page.click("#undo");
  assert.equal(await count(),1);
  await page.click("#next");
  await page.keyboard.press("l");
  await page.keyboard.press("r");
  assert.equal(await count(),3);
  await page.click("#filters button:has-text('Later')");
  assert.equal(await title(),"Import folders");
  await page.click("#clear");
  assert.equal(await count(),2);
  await page.click("#undo-empty");
  assert.equal(await count(),3);
  await page.fill("#search","watcher checking");
  await page.locator(".result").first().click();
  const resume = await title();
  assert.match(resume,/watcher checking/i);
  await page.fill("#notes","Undecided");
  const [download] = await Promise.all([page.waitForEvent("download"),page.click("#export")]);
  const data = await fs.readFile(await download.path());
  const snapshot = JSON.parse(data);
  assert.equal(snapshot.reviews.length,4);
  assert.equal(snapshot.reviews[0].notes,note);
  assert.deepEqual(snapshot.reviews[0].path,["file","import files…"]);
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  assert.equal(await count(),0);
  const upload = buffer => page.setInputFiles("#file",{name:"triage.json",mimeType:"application/json",buffer});
  await upload(data);
  await page.click("#details button");
  assert.equal(await title(),resume);
  assert.equal(await page.inputValue("#notes"),"Undecided");
  assert.equal(await count(),3);
  await upload(Buffer.from('{"format":"invalid"}'));
  await page.waitForSelector("dialog[open]");
  await page.keyboard.press("Escape");
  assert.equal(await count(),3);
  await page.setViewportSize({width:375,height:780});
  await page.click("#browse");
  await page.fill("#search","delete all false-positive");
  await page.locator(".result").first().click();
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.uncheck("#auto");
  const before = await title();
  await page.click('#choices [data-choice="remove"]');
  assert.equal(await title(),before);
  await page.setViewportSize({width:1280,height:900});
  // Every catalogue path must be reachable in the tree, including submenus.
  assert(await page.evaluate(() => {
    for (const { path } of entries) {
      for (let i = 1; i < path.length; i++) expanded.add(key(path.slice(0,i)));
    }
    renderTree();
    return document.querySelectorAll("#tree button:not(.group)").length === entries.length;
  }));
  assert.deepEqual(errors,[]);
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  try { await test(browser); }
  finally { await browser.close(); }
})();
