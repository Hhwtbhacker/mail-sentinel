import { chromium } from "playwright-core";
import assert from "node:assert/strict";
import { fixture } from "./fixture.ts";
const f = await fixture();
try {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  try {
    const page = await browser.newPage();
    const errors: Error[] = [];
    page.on("pageerror", (e) => errors.push(e));
    page.setDefaultTimeout(12000);
    await page.goto(f.url);
    await page.click("#authSwitch");
    await page.fill("[name=email]", "user@example.org");
    await page.fill("[name=password]", "test-user-1234");
    await page.click("#authSubmit");
    await page.selectOption("#themeSelect", "dark");
    await page.reload();
    await page.waitForSelector("html[data-theme=dark]");
    await page.click(".add-box summary");
    await page.fill("[name=address]", "demo@qq.com");
    await page.fill("[name=secret]", "mock-secret");
    await page.click("#mailboxForm button");
    await page.click(".mailbox-actions button:first-child");
    await page.getByText("验证码：123456", { exact: true }).waitFor();
    await page.click("#markAllRead");
    await page.waitForSelector("#markAllRead:disabled");
    await page.fill("#apiKey", "mock-key-test");
    await page.click("#keyForm button");
    await page.waitForSelector('#keyStatus:text("已配置")');
    await page.click("#summaryToggle");
    await page.fill("#chatInput", "测试");
    await page.click("#chatSend");
    await page.getByText("测试回复").waitFor();
    await page.click("#compose summary");
    await page.fill("#draftRecipient", "test@example.org");
    await page.fill("#draftPrompt", "问候");
    await page.click("#draftGenerate");
    await page.fill("#draftBody", "人工修改");
    assert.equal(f.sent.length, 0);
    page.once("dialog", (d) => d.accept());
    await page.click("#draftSend");
    await page.waitForSelector("#draftPreview", { state: "hidden" });
    assert.deepEqual(f.sent, ["人工修改"]);
    await page.click("#logoutBtn");
    await page.waitForSelector("#authView");
    assert.deepEqual(errors, []);
    console.log("Chromium smoke passed");
  } finally {
    await browser.close();
  }
} finally {
  f.close();
}
