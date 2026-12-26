import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./fixture.ts";
test("账号隔离、验证码、分析、草稿确认、发送幂等性与用量", async (t) => {
  const f = await fixture();
  t.after(f.close);
  const { record } = await import("../backend/monitor.ts");
  const { one } = await import("../backend/db.ts");
  async function api(
    path: string,
    token = "",
    body?: object,
    status = 200,
    method = body ? "POST" : "GET",
  ) {
    const r = await fetch(f.url + "/api/" + path, {
      method,
      headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    const data = await r.json();
    assert.equal(r.status, status, JSON.stringify(data));
    return data;
  }
  await api("me", "", undefined, 401);
  const creds = { email: "a@example.org", password: "test-example-123" };
  const a = (await api("register", "", creds)).token;
  const b = (await api("register", "", { ...creds, email: "b@example.org" })).token;
  await api("login", "", creds);
  await api("settings/api-key", a, { api_key: "mock-test-api" }, 200, "PUT");
  await api("mailboxes", a, { provider: "qq", address: "demo@qq.com", secret: "mock-secret" });
  await api("mailboxes/1/check", b, {}, 404);
  await api("mailboxes/1/check", a, {});
  assert.equal((await api("reminders", a))[0].summary, "验证码：123456");
  assert.deepEqual(await api("reminders", b), []);
  assert.equal(f.calls.length, 0);
  const box = one<import("../backend/db.ts").Box>("SELECT * FROM mailboxes")!;
  const msg = {
    uid: "2",
    sender: "alice",
    subject: "hello",
    date: "",
    recent: true,
    body_preview: "private-body",
  };
  record(box, msg);
  record(box, msg);
  const opts = { mailbox_id: 1, recipient: "test@example.org" };
  const draft = await api("mail/draft", a, { ...opts, prompt: "hello" });
  assert.equal(f.sent.length, 0);
  const send = { ...opts, subject: draft.subject, body: "edited", request_id: crypto.randomUUID() };
  await api("mail/send", b, send, 404);
  await api("mail/send", a, send);
  await api("mail/send", a, send, 409);
  assert.deepEqual(f.sent, ["edited"]);
  assert.equal((await api("chat", a, { message: "hello" })).reply, "测试回复");
  assert.ok(!f.calls.join("").includes("123456"));
  assert.ok(!f.calls.join("").includes("private-body"));
  assert.equal((await api("usage", a)).total_tokens, 20);
  assert.equal((await api("reminders/read-all", a, {})).updated, 2);
  await api("logout", a, {});
  await api("me", a, undefined, 401);
});
