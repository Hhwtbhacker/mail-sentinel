import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./fixture.ts";
test("OAuth 状态只能使用一次，刷新令牌轮换后仍能读取", async (t) => {
  Object.assign(process.env, { GOOGLE_CLIENT_ID: "test", GOOGLE_CLIENT_SECRET: "mock" });
  const f = await fixture("http://localhost:8000");
  t.after(f.close);
  const real = globalThis.fetch;
  mock.method(globalThis, "fetch", async (url: string, opts?: RequestInit) => {
    if (url !== "https://oauth2.googleapis.com/token") return real(url, opts);
    const refresh = String(opts?.body).includes("grant_type=refresh_token");
    return Response.json({ access_token: "access", refresh_token: refresh ? "rotated" : "initial" });
  });
  const r = await fetch(f.url + "/api/register", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email: "owner@example.org", password: "test-example-123" }),
  });
  const { token } = await r.json();
  const start = await fetch(f.url + "/api/oauth/google/start", {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
    body: JSON.stringify({ address: "owner@gmail.com" }),
  });
  assert.equal(start.status, 200);
  const url = new URL((await start.json()).url);
  assert.equal(url.hostname, "accounts.google.com");
  const callback = f.url + "/api/oauth/google/callback?code=mock&state=" + url.searchParams.get("state");
  for (const result of ["success", "failed"]) {
    const res = await fetch(callback, { redirect: "manual" });
    assert.equal(res.headers.get("location"), "/?oauth=" + result);
  }
  const { one } = await import("../backend/db.ts");
  const { credentials } = await import("../backend/oauth.ts");
  const { dec } = await import("../backend/security.ts");
  const box = () => one<import("../backend/db.ts").Box>("SELECT * FROM mailboxes")!;
  assert.equal(dec(box().secret), "initial");
  assert.equal((await credentials(box())).accessToken, "access");
  assert.equal(dec(box().secret), "rotated");
});
