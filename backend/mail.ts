import { Router } from "express";
import { z } from "zod";
import { all, now, one, run, type Box } from "./db.ts";
import { email, enc, fail } from "./security.ts";
import { check, disconnect } from "./monitor.ts";
export const mail = Router();
const id = z.coerce.number().int().positive();
mail.get("/mailboxes", (req, res) => {
  res.json(
    all(
      "SELECT id,provider,address,interval_minutes,next_check,last_check,last_error FROM mailboxes WHERE user_id=? ORDER BY id DESC",
      req.account.id,
    ),
  );
});
mail.post("/mailboxes", (req, res) => {
  const b = z
    .object({
      provider: z.literal("qq"),
      address: email.regex(/@(qq|foxmail)\.com$/),
      secret: z.string().min(8).max(300),
      interval_minutes: z.number().int().min(5).max(1440).default(30),
    })
    .parse(req.body);
  if (
    !run(
      "INSERT OR IGNORE INTO mailboxes(user_id,provider,address,secret,interval_minutes,next_check) VALUES(?,?,?,?,?,?)",
      req.account.id,
      b.provider,
      b.address,
      enc(b.secret),
      b.interval_minutes,
      now(),
    ).changes
  )
    fail(409, "邮箱已添加");
  res.json({ ok: true });
});
mail.delete("/mailboxes/:id", (req, res) => {
  const key = id.parse(req.params.id);
  if (run("DELETE FROM mailboxes WHERE id=? AND user_id=?", key, req.account.id).changes)
    disconnect(key);
  res.json({ ok: true });
});
mail.post("/mailboxes/:id/check", async (req, res) => {
  const b = one<Box>(
    "SELECT * FROM mailboxes WHERE id=? AND user_id=?",
    id.parse(req.params.id),
    req.account.id,
  );
  if (!b) fail(404, "邮箱不存在");
  if (b.last_check && now() - b.last_check < 60) fail(429, "请等待一分钟后再次检查");
  await check(b);
  res.json({ ok: true });
});
const links = {
  qq: "https://mail.qq.com/",
  google: "https://mail.google.com/mail/u/0/#inbox",
  microsoft: "https://outlook.live.com/mail/0/",
};
mail.get("/reminders", (req, res) => {
  res.json(
    all<{ provider: Box["provider"] }>(
      `SELECT r.id,m.address,m.provider,r.sender,r.subject,r.reason,r.summary,r.priority,r.created_at,r.read_at,t.input_tokens,t.output_tokens,t.total_tokens
 FROM reminders r JOIN mailboxes m ON m.id=r.mailbox_id LEFT JOIN token_usage t ON t.mailbox_id=r.mailbox_id AND t.uid=r.uid
 WHERE r.user_id=? ORDER BY r.created_at DESC LIMIT 100`,
      req.account.id,
    ).map((r) => ({ ...r, mail_url: links[r.provider] })),
  );
});
mail.post("/reminders/read-all", (req, res) => {
  const result = run(
    "UPDATE reminders SET read_at=? WHERE user_id=? AND read_at IS NULL",
    now(),
    req.account.id,
  );
  res.json({ ok: true, updated: result.changes });
});
mail.post("/reminders/:id/read", (req, res) => {
  run(
    "UPDATE reminders SET read_at=? WHERE id=? AND user_id=?",
    now(),
    id.parse(req.params.id),
    req.account.id,
  );
  res.json({ ok: true });
});
mail.post("/push", (req, res) => {
  const payload = z
    .object({
      endpoint: z.string().url().max(2000).startsWith("https://"),
      keys: z.object({ auth: z.string(), p256dh: z.string() }),
    })
    .parse(req.body);
  run(
    "INSERT INTO push_subscriptions(user_id,endpoint,payload) VALUES(?,?,?) ON CONFLICT(endpoint) DO UPDATE SET user_id=excluded.user_id,payload=excluded.payload",
    req.account.id,
    payload.endpoint,
    JSON.stringify(payload),
  );
  res.json({ ok: true });
});
