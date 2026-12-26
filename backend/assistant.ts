import { Router } from "express";
import { z } from "zod";
import nodemailer from "nodemailer";
import { agent, options } from "./ai.ts";
import { one, all, run, now, usage, type Box } from "./db.ts";
import { dec, fail } from "./security.ts";
export const assistant = Router();
assistant.get("/usage", (req, res) => {
  res.json(usage(req.account.id));
});
assistant.get("/chat", (req, res) => {
  res.json(
    all(
      "SELECT id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 40",
      req.account.id,
    ).reverse(),
  );
});
assistant.post("/chat", async (req, res) => {
  const b = options.extend({ message: z.string().trim().min(1).max(4000) }).parse(req.body),
    u = req.account;
  const r = await agent("chat", u.id, u.api_key, b.message, b);
  run(
    "INSERT INTO chat_messages(user_id,role,content,created_at) VALUES(?,'user',?,?)",
    u.id,
    b.message,
    now(),
  );
  run(
    "INSERT INTO chat_messages(user_id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,'assistant',?,?,?,?,?,?,?)",
    u.id,
    r.reply,
    b.model,
    b.effort,
    ...r.values,
    now(),
  );
  res.json({ reply: r.reply, usage: r.usage });
});
const address = {
  mailbox_id: z.number().int().positive(),
  recipient: z.string().trim().email().max(254),
};
const draft = z.object({
  subject: z
    .string()
    .trim()
    .min(1)
    .max(300)
    .regex(/^[^\r\n]+$/),
  body: z.string().trim().min(1).max(10000),
});
function sender(id: number, box: number) {
  return (
    one<Box>("SELECT * FROM mailboxes WHERE id=? AND user_id=? AND provider='qq'", box, id) ??
    fail(404, "请先连接一个 QQ 邮箱作为发件箱")
  );
}
assistant.post("/mail/draft", async (req, res) => {
  const b = options.extend({ ...address, prompt: z.string().trim().min(1).max(4000) }).parse(req.body),
    u = req.account;
  const from = sender(u.id, b.mailbox_id);
  const input = { sender: from.address, recipient: b.recipient, prompt: b.prompt };
  const r = await agent("draft", u.id, u.api_key, JSON.stringify(input), b);
  const content = draft.parse(r.data);
  run(
    "INSERT INTO draft_usage(user_id,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,?,?,?,?)",
    u.id,
    ...r.values,
    now(),
  );
  res.json({ ...content, sender: from.address, recipient: b.recipient, usage: r.usage });
});
export async function deliver(from: Box, to: string, subject: string, text: string) {
  const smtp = nodemailer.createTransport({
    host: "smtp.qq.com",
    port: 465,
    secure: true,
    connectionTimeout: 25000,
    auth: { user: from.address, pass: dec(from.secret) },
  });
  await smtp.sendMail({ from: from.address, to, subject, text });
}
assistant.post("/mail/send", async (req, res) => {
  const b = draft
      .extend({ ...address, request_id: z.string().regex(/^[a-zA-Z0-9_-]{20,100}$/) })
      .parse(req.body),
    id = req.account.id;
  const from = sender(id, b.mailbox_id);
  const count = one<{ n: number }>(
    "SELECT count(*) n FROM outbound_mail WHERE user_id=? AND created_at>? AND status IN ('pending','sent')",
    id,
    now() - 3600,
  )!;
  if (count.n >= 10) fail(429, "每小时最多发送 10 封邮件");
  const result = run(
    "INSERT OR IGNORE INTO outbound_mail(user_id,request_id,mailbox_id,recipient,subject,status,created_at) VALUES(?,?,?,?,?,'pending',?)",
    id,
    b.request_id,
    b.mailbox_id,
    b.recipient,
    b.subject,
    now(),
  );
  if (!result.changes) fail(409, "该发送请求已提交，请勿重复发送");
  try {
    await deliver(from, b.recipient, b.subject, b.body);
  } catch {
    run("UPDATE outbound_mail SET status='failed' WHERE id=?", result.lastInsertRowid);
    fail(502, "发送失败，请检查原邮箱发件箱后再决定是否重试");
  }
  run("UPDATE outbound_mail SET status='sent' WHERE id=?", result.lastInsertRowid);
  res.json({ ok: true, sender: from.address, recipient: b.recipient });
});
