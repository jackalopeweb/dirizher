// End-to-end test of the two packaged apps using temporary WebView2 profiles.
const { chromium } = require("playwright-core");
const path = require("node:path");
const fs = require("node:fs");
const { spawn } = require("node:child_process");
const wait = (n) => new Promise((r) => setTimeout(r, n));
const output = path.resolve(__dirname, "..", "test-output");
fs.mkdirSync(output, { recursive: true });
const profile = fs.mkdtempSync(path.join(output, "run-"));
const sessions = [];
const dist = process.argv[2] || path.resolve(__dirname, "..", "dist");
async function start(role, port) {
  const home = path.join(profile, role);
  fs.mkdirSync(path.join(home, "Dirizher"), { recursive: true });
  fs.writeFileSync(path.join(home, "Dirizher", "role.txt"), role);
  const file = path.resolve(dist, role, role + ".exe");
  const proc = spawn(file, [], {
    windowsHide: true,
    env: {
      ...process.env,
      LOCALAPPDATA: home,
      APPDATA: profile,
      COMPUTERNAME: role === "teacher" ? "TEACHER-01" : "STUDENT-08",
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        "--remote-debugging-port=" + port + " --remote-debugging-address=127.0.0.1",
    },
  });
  sessions.push(proc);
  let browser;
  for (let i = 0; i < 80; i++) {
    await wait(180);
    if (proc.exitCode !== null) throw Error("process exit " + proc.exitCode);
    try {
      const resp = await fetch("http://127.0.0.1:" + port + "/json/list");
      if ((await resp.json()).length) {
        browser = await chromium.connectOverCDP("http://127.0.0.1:" + port);
        break;
      }
    } catch {}
  }
  if (!browser) throw Error("Could not connect to test window " + role);
  let page = browser.contexts()[0].pages()[0];
  page.setDefaultTimeout(7500);
  page.on("pageerror", (e) => console.log("JS error", e.message));
  await page.waitForSelector("header").catch(async (e) => {
    console.log("Page", page.url().slice(0, 40), (await page.content()).slice(0, 400));
    throw e;
  });
  console.log("Opened", role);
  if (port !== 19653) {
    await page.waitForSelector("form[data-mode=save]");
    if (role === "teacher") {
      await page.fill("[name=new_pin]", "398712");
      await page.fill("[name=repeat]", "398712");
    }
    await page.click("dialog button[type=submit]");
    await page.waitForSelector("dialog", { state: "hidden" });
  }
  return { page, proc };
}
async function shot(page, name) {
  await page.screenshot({ omitBackground: true, path: path.join(profile, name + ".png") });
}
(async () => {
  console.log("Test output:", profile);
  let ts = await start("teacher", 19651);
  let t = ts.page;
  await shot(t, "teacher");
  let ss = await start("student", 19652);
  const s = ss.page;
  await shot(s, "student");
  await t.click("[data-help]");
  await t.locator("dialog[open]").waitFor();
  if ((await t.locator("dialog .credit a").getAttribute("href")) !== "https://jackalope-design.ru/")
    throw Error("Missing credit");
  await t.click("[data-dismiss]");
  await t.hover('[data-win="max"]');
  await wait(250);
  if (
    await t.locator("[data-win=max]").evaluate((el) => getComputedStyle(el).backgroundImage !== "none")
  )
    throw Error("Caption glow");
  await t.hover("[data-settings]");
  await wait(250);
  if (
    !(await t
      .locator("[data-settings]")
      .evaluate((el) => el.style.backgroundImage.includes("gradient")))
  )
    throw Error("Missing button glow");
  await t.click("[data-settings]");
  if (await t.locator("dialog .credit").count()) throw Error("Settings credit");
  await t.click("dialog [data-role=student]");
  await t.fill("[name=current]", "111111");
  await t.click("dialog button[type=submit]");
  await t.getByText("Неверный PIN").waitFor();
  await t.click("dialog [data-dismiss]");
  const dimensions = () =>
    t.evaluate(() => [
      innerWidth,
      innerHeight,
      document.querySelector(".board").clientHeight,
      document.querySelector(".center").clientHeight,
    ]);
  const before = await dimensions();
  await t.click('[data-action="open"]');
  await t.waitForSelector(".ticker");
  await wait(500);
  const after = await dimensions();
  if (before.slice(0, 3).join() !== after.slice(0, 3).join() || after[3] >= before[3])
    throw Error("Layout resized");
  console.log("Caption, glow, role PIN, credit and layout PASS", before, after);
  try {
    if (process.env.TEST_MANUAL_IP) throw Error("manual mode");
    await s.waitForSelector("[data-select]", { timeout: 4200 });
    console.log("found via UDP broadcast");
  } catch {
    console.log("fallback to manual loopback");
    await s.click("[data-manual]");
    await s.fill("input", "127.0.0.1");
    await s.click("#dialog [type=submit]");
  }
  await s.click("[data-select]");
  let a = await t.locator(".code").innerText();
  let b = await s.locator(".code").innerText();
  if (a !== b) throw Error("code mismatch");
  await shot(t, "teacher-request");
  await shot(s, "student-code");
  await t.click("[data-reject]");
  await s.getByText(/Заявка отклонена/).waitFor();
  await s.click("[data-select]");
  a = await t.locator(".code").innerText();
  b = await s.locator(".code").innerText();
  if (a !== b) throw Error("retry code mismatch");
  await t.click("[data-approve]");
  await s.getByText("Подключено", { exact: true }).waitFor();
  await t.waitForSelector(".online");
  await t.click('[data-action="close"]');
  await t.waitForSelector(".ticker.closing", { state: "attached" });
  await t.waitForSelector(".ticker", { state: "detached" });
  console.log("Reverse animation PASS");
  await t.waitForSelector('[data-action="open"]');
  console.log("both applications connected");
  await shot(t, "teacher-online");
  await t.click("[data-settings]");
  await t.click("dialog [data-updates]");
  await t.waitForSelector("[data-job=check]");
  await t.click("dialog [data-dismiss]");
  await shot(s, "student-online");
  if (process.env.TEST_ATTENTION) {
    const startScreens = async (selector) => {
      const next = s.context().waitForEvent("page", { timeout: 9000 });
      await t.click(selector);
      const screen = await next;
      await screen.waitForSelector("#openPin", { timeout: 5000 });
      await t.getByText("Снять заставку", { exact: true }).waitFor({ timeout: 9500 });
      return screen;
    };
    let screen = await startScreens(".focusBtn");
    await shot(screen, "attention");
    await t.click(".attentionControls [data-attention=off]");
    await screen.waitForEvent("close", { timeout: 7000 });
    console.log("Teacher release PASS");
    screen = await startScreens(".attentionControls [data-attention=on]");
    await screen.click("#openPin");
    for (const pin of ["111111", "398712"]) {
      await screen.fill("input", pin);
      await screen.click("form button");
      if (pin === "111111") await screen.getByText("Неверный PIN").waitFor({ timeout: 3000 });
    }
    await screen.waitForEvent("close", { timeout: 7000 });
    await t.waitForSelector(".focusBtn[data-attention=on]", { timeout: 10000 });
    console.log("PIN release PASS");
  }
  if (process.env.TEST_SITE) {
    const browser = await chromium.launch({
      channel: "chrome",
      headless: false,
      args: ["--window-size=540,450", "--no-first-run"],
    });
    try {
      const page = await browser.newPage();
      await page.route("**/*", (route) =>
        route.fulfill({
          contentType: "text/html",
          body: "<title>Dirizher QA</title>Dirizher local QA",
        }),
      );
      await page.goto("https://yandex.ru/games/app/123?private=secret");
      await page.bringToFront();
      await t.locator(".siteChip", { hasText: "Яндекс Игры" }).waitFor({ timeout: 15000 });
      if ((await t.innerText(".siteChip")) !== "Яндекс Игры") throw Error("Expected Yandex Games");
      await t.click(".siteChip");
      await t.click("[data-field=denied]");
      await t.waitForSelector("[data-field=denied].marked");
      await t.click("dialog [data-dismiss]");
      console.log("Site PASS");
    } finally {
      await browser.close();
    }
  }
  await t.click("[data-rename]");
  await t.fill("input[name=alias]", "Парта 12");
  await t.click("button[data-alias]");
  await t.getByText("Парта 12", { exact: false }).first().waitFor();
  await t.click(".task-open");
  await t.click("#running");
  const testApp = process.env.DIRIZHER_FIXTURE;
  if (!testApp || !/^dirizher-fixture-[a-f0-9]+\.exe$/.test(path.basename(testApp)))
    throw Error("Expected an isolated fixture");
  function launchFixture(mode) {
    const proc = spawn(testApp, [mode]);
    sessions.push(proc);
    return proc;
  }
  const demo = launchFixture("normal");
  const fixtureName = path.basename(testApp);
  await t.click('[data-exe="' + fixtureName + '"]', { timeout: 14000 });
  for (let n = 0; n < 65 && demo.exitCode === null; n++) await wait(100);
  if (demo.exitCode !== 0) {
    console.log(await t.innerText("#taskNote"));
    throw Error("Expected WM_CLOSE");
  }
  console.log("Normal close PASS");
  const stubborn = launchFixture("save");
  await t.getByText("Окно открыто", { exact: true }).waitFor({ timeout: 11000 });
  if (stubborn.exitCode !== null) throw Error("Forced close");
  stubborn.kill();
  console.log("Save prompt preserved PASS");
  await t.click("#saved");
  await t.waitForSelector(".marked");
  await t.click("dialog [data-dismiss]");
  await t.click('[data-tasks="class"]');
  await t.click("#sites");
  await t.fill("#linkInput", "https://www.yandex.ru/games/app/123?test=123");
  await t.click("[data-link]");
  await t.waitForSelector('[data-item="yandex.ru/games"].marked');
  await t.click("dialog [data-dismiss]");
  const sitesSwitch = ".lessonBar [data-list=sites]";
  await t.click(sitesSwitch);
  await t.waitForSelector(sitesSwitch + "[aria-pressed=false]");
  await t.click(sitesSwitch);
  await t.waitForSelector(sitesSwitch + "[aria-pressed=true]");
  await t.click('[data-tasks="class"]');
  await t.click("#sites");
  await t.click("[data-site]");
  await t.click("#exceptions");
  await t.fill("#linkInput", "https://school.example/lesson");
  await t.click("[data-link]");
  await t.waitForSelector('[data-item="school.example"][aria-pressed=true]');
  await t.click('[data-item="school.example"]');
  await t.waitForSelector("[data-mode=only_sites]:disabled");
  console.log("Site rules PASS");
  await t.click("dialog [data-dismiss]");
  await s.click("[data-win=close]");
  await wait(350);
  await s.evaluate(() => window.ipc.postMessage("tray:preferences"));
  await s.fill("[name=current]", "111111");
  await s.click("dialog button[type=submit]");
  await s.getByText("Неверный PIN").waitFor();
  await s.click("[data-dismiss]");
  await t.click("[data-settings]");
  await t.fill("[name=new_pin]", "508124");
  await t.fill("[name=current]", "398712");
  await t.fill("[name=repeat]", "508124");
  await t.click("dialog button[type=submit]");
  await t.waitForSelector("dialog", { state: "hidden" });
  await wait(3000);
  await t.click("[data-filter=off]");
  await t.getByText("Все компьютеры в сети").waitFor();
  await t.click("nav [data-filter=all]");
  if (process.env.TEST_ATTENTION) {
    const next = s.context().waitForEvent("page", { timeout: 9000 });
    await t.click(".focusBtn");
    const screen = await next;
    await screen.waitForSelector("#openPin", { timeout: 5000 });
    const start = Date.now();
    ts.proc.kill();
    await screen.waitForEvent("close", { timeout: 20000 });
    console.log("lost connection release", Date.now() - start);
  } else ts.proc.kill();
  await s.getByText("Восстанавливаю связь").waitFor({ timeout: 13500 });
  console.log("student noticed offline");
  await wait(600);
  ts = await start("teacher", 19653);
  t = ts.page;
  await t.waitForSelector(".online", { timeout: 15000 });
  await s.getByText("Подключено", { exact: true }).waitFor();
  console.log("automatic reconnect PASS");
  await t.locator("[data-rename]").filter({ hasText: "Парта 12" }).waitFor();
  await t.click(".task-open");
  await t.click("#saved");
  await t.click("#bulkOff");
  await t.waitForSelector("#bulkOff:disabled");
  await t.click("#bulkOn");
  await t.waitForSelector(".marked");
  await t.click("#saved");
  await t.click("#taskList [data-exe]");
  await t.getByText("Список пуст").waitFor();
  await t.click("dialog [data-dismiss]");
  await t.click("[data-forget]");
  await t.click("[data-confirm]");
  await t.getByText("Подключи первый компьютер").waitFor();
  await s.getByText(/удалил привязку/).waitFor({ timeout: 12500 });
  console.log("revocation PASS");
  await s.click("[data-settings]");
  await s.fill("[name=current]", "398712");
  await s.click("dialog button[type=submit]");
  await s.getByText("Неверный PIN").waitFor();
  await s.fill("[name=current]", "508124");
  await s.click("dialog button[type=submit]");
  await s.click("[data-exit]");
  await s.click("dialog button[type=submit]");
  await wait(1500);
  if (ss.proc.exitCode !== 0) throw Error("PIN exit failed");
  console.log("PIN rotation and offline exit PASS");
})()
  .catch((err) => {
    console.error(err);
    process.exitCode = 1;
  })
  .finally(async () => {
    for (const p of sessions) {
      if (p.exitCode === null && !p.killed) p.kill();
    }
    await wait(250);
    process.exit(process.exitCode || 0);
  });
