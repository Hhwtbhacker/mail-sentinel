import { randomBytes } from "node:crypto";
import { once } from "node:events";
import nodemailer from "nodemailer";
import { ImapFlow } from "imapflow";
import { mock } from "node:test";
export async function fixture(origin = "") {
  Object.assign(process.env, {
    DB_PATH: ":memory:",
    SESSION_SECRET: randomBytes(32).toString("hex"),
    DATA_ENCRYPTION_KEY: randomBytes(32).toString("base64url") + "=",
    PUBLIC_ORIGIN: origin,
    COOKIE_SECURE: "false",
    VAPID_PRIVATE_KEY: "",
  });
  const { app } = await import("../backend/server.ts");
  const server = app.listen(0, "127.0.0.1");
  await once(server, "listening");
  const info = server.address();
  if (!info || typeof info === "string") throw Error();
  const url = "http://127.0.0.1:" + info.port;
  const p = ImapFlow.prototype;
  mock.method(p, "connect", async () => true);
  mock.method(p, "mailboxOpen", async () => ({}));
  mock.method(p, "close", () => {});
  mock.method(p, "search", async () => [1]);
  mock.method(p, "fetchAll", async () => [
    { uid: 1, internalDate: new Date(), envelope: { subject: "登录验证码" } },
  ]);
  mock.method(p, "fetchOne", async () => ({
    source: Buffer.from("Content-Type: text/plain; charset=utf-8\r\n\r\n123456"),
  }));
  const sent: string[] = [];
  mock.method(nodemailer, "createTransport", () => ({
    sendMail: async (m: { text: string }) => {
      sent.push(m.text);
    },
  }));
  const realFetch = globalThis.fetch;
  const calls: string[] = [];
  mock.method(globalThis, "fetch", async (input: string, init: RequestInit) => {
    if (input.startsWith(url)) return realFetch(input, init);
    if (input !== "https://api.deepseek.com/chat/completions") throw Error("unexpected network access");
    const body = String(init.body);
    calls.push(body);
    const { tools, messages } = JSON.parse(body);
    const name = tools[0].function.name;
    const args =
      name === "record_draft"
        ? { subject: "测试主题", body: "测试正文" }
        : name === "record_reminder"
          ? { uid: "2", priority: "high", reason: "待办", summary: "任务" }
          : {};
    const message =
      messages.at(-1).role === "tool"
        ? { content: "测试回复" }
        : {
            role: "assistant",
            tool_calls: [
              { id: "a", type: "function", function: { name, arguments: JSON.stringify(args) } },
            ],
          };
    return Response.json({
      choices: [{ message }],
      usage: { prompt_tokens: 3, completion_tokens: 2, total_tokens: 5 },
    });
  });
  return {
    url,
    sent,
    calls,
    close() {
      mock.restoreAll();
      server.closeAllConnections();
      server.close();
    },
  };
}
