import { ImapFlow } from "imapflow";
import { simpleParser } from "mailparser";
import { sendNotification, type PushSubscription } from "web-push";
import { z } from "zod";
import { type Box, type User, all, one, run, now, db } from "./db.ts";
import { credentials } from "./oauth.ts";
import { agent } from "./ai.ts";
const hosts = { qq: "imap.qq.com", google: "imap.gmail.com", microsoft: "outlook.office365.com" };
const clients = new Map<number, ImapFlow>();
export function disconnect(id: number) {
  const client = clients.get(id);
  clients.delete(id);
  client?.close();
}
export interface Incoming {
  uid: string;
  sender: string;
  subject: string;
  date: string;
  body_preview: string;
  recent: boolean;
}
export async function receive(b: Box) {
  let client = clients.get(b.id);
  if (!client?.usable) {
    client = new ImapFlow({
      host: hosts[b.provider],
      port: 993,
      secure: true,
      auth: await credentials(b),
      logger: false,
      connectionTimeout: 20000,
    });
    const current = client;
    client.on("error", () => {
      if (clients.get(b.id) === current) disconnect(b.id);
    });
    clients.set(b.id, client);
    await client.connect();
    await client.mailboxOpen("INBOX", { readOnly: true });
  }
  try {
    const ids = await client.search({ all: true }, { uid: true });
    const fresh = (ids || [])
      .slice(-100)
      .filter(
        (uid) =>
          !one("SELECT 1 FROM processed_messages WHERE mailbox_id=? AND uid=?", b.id, String(uid)),
      );
    const messages: Incoming[] = [];
    if (!fresh.length) return messages;
    const headers = await client.fetchAll(
      fresh,
      { internalDate: true, envelope: true, uid: true },
      { uid: true },
    );
    for (const h of headers) {
      const arrival = new Date(h.internalDate ?? 0).getTime() / 1000;
      const recent = arrival >= now() - 172800 && arrival <= now() + 3600;
      let body_preview = "";
      if (recent) {
        const row = await client.fetchOne(
          String(h.uid),
          { source: { start: 0, maxLength: 32768 } },
          { uid: true },
        );
        if (row && row.source) {
          const mail = await simpleParser(row.source, {
            skipImageLinks: true,
            skipTextToHtml: true,
          }).catch(() => null);
          body_preview = (mail?.text || "").replace(/\s+/g, " ").trim().slice(0, 2000);
        }
      }
      const from = h.envelope?.from?.[0];
      messages.push({
        uid: String(h.uid),
        recent,
        body_preview,
        sender: [from?.name, from?.address].filter(Boolean).join(" ").slice(0, 300),
        subject: (h.envelope?.subject || "（无主题）").slice(0, 300),
        date: h.envelope?.date?.toString() || "",
      });
    }
    return messages;
  } finally {
    if (b.provider !== "qq") disconnect(b.id);
  }
}
export function verification(subject: string, body: string) {
  const code = /^\d{4,8}$/.test(body)
    ? body
    : (subject + " " + body).match(
        /(?:验证码|校验码|动态码|登录代码|认证码|verification code|security code|one.time code|login code|sign.in code|guard code|passcode|otp(?: code)?)\s*(?:为|是|[:：#-]|is)?\s*((?=[A-Za-z0-9]*\d)[A-Za-z0-9]{4,8})(?![A-Za-z0-9])/i,
      )?.[1];
  if (code) return "验证码：" + code;
  if (
    !/验证码|校验码|动态码|一次性密码|登录代码|认证码|身份验证|电子邮件验证|verification code|security code|one-time code|otp code|login code|sign-in code|guard code|passcode|2fa/i.test(
      subject,
    )
  )
    return null;
  const numbers = body.replace(/https?:\/\/\S+/gi, "").match(/(?<![A-Za-z0-9])\d{6,8}(?![A-Za-z0-9])/g);
  return numbers?.length === 1 ? "验证码：" + numbers[0] : "验证邮件未找到明确的验证码，请在原邮箱核实";
}
async function notify(b: Box, title: string, summary: string) {
  const {
    VAPID_PUBLIC_KEY: publicKey,
    VAPID_PRIVATE_KEY: privateKey,
    VAPID_SUBJECT: subject,
  } = process.env;
  if (!publicKey || !privateKey || !subject) return;
  await Promise.allSettled(
    all<{ payload: string }>("SELECT payload FROM push_subscriptions WHERE user_id=?", b.user_id).map(
      async (row) =>
        sendNotification(
          JSON.parse(row.payload) as PushSubscription,
          JSON.stringify({ title, body: "收件邮箱：" + b.address + "\n" + summary }),
          { vapidDetails: { subject, privateKey, publicKey } },
        ),
    ),
  );
}
const queue: Array<() => Promise<void>> = [];
let active = 0;
function drain() {
  while (active < 2 && queue.length) {
    const task = queue.shift()!;
    active++;
    void task()
      .catch(() => console.warn("邮件分析失败，保留普通提醒"))
      .finally(() => {
        active--;
        drain();
      });
  }
}
export function record(b: Box, m: Incoming) {
  const u = one<User>("SELECT * FROM users WHERE id=?", b.user_id);
  if (!u) return;
  const otp = verification(m.subject, m.body_preview);
  const summary =
    otp || (u.body_summary_enabled && m.body_preview.slice(0, 100)) || "新邮件，点击查看原文";
  db.exec("BEGIN");
  let added = false;
  try {
    const seen = run("INSERT OR IGNORE INTO processed_messages VALUES(?,?)", b.id, m.uid);
    if (seen.changes && m.recent)
      added = !!run(
        "INSERT OR IGNORE INTO reminders(user_id,mailbox_id,uid,sender,subject,reason,priority,created_at,summary) VALUES(?,?,?,?,?,?,?,?,?)",
        u.id,
        b.id,
        m.uid,
        m.sender,
        m.subject,
        otp ? "新验证码邮件，请及时核对" : "收到新邮件",
        otp ? "high" : "normal",
        now(),
        summary,
      ).changes;
    db.exec("COMMIT");
  } catch (e) {
    db.exec("ROLLBACK");
    throw e;
  }
  if (!added) return;
  void notify(b, m.subject, summary).catch(() => console.warn("推送失败"));
  if (otp || !u.api_key) return;
  const input = JSON.stringify({
    ...m,
    body_preview: u.body_summary_enabled ? m.body_preview : undefined,
  });
  queue.push(async () => {
    const result = await agent("triage", u.id, u.api_key, input);
    const d = z
      .object({
        uid: z.literal(m.uid),
        priority: z.enum(["low", "normal", "high"]),
        reason: z.string(),
        summary: z.string().optional(),
      })
      .parse(result.data);
    const changed = run(
      "UPDATE reminders SET priority=?,reason=?,summary=? WHERE mailbox_id=? AND uid=? AND user_id=?",
      d.priority,
      d.reason.slice(0, 40),
      u.body_summary_enabled && d.summary ? d.summary.slice(0, 100) : summary,
      b.id,
      m.uid,
      u.id,
    );
    if (changed.changes && result.usage)
      run(
        "INSERT OR IGNORE INTO token_usage(user_id,mailbox_id,uid,address,subject,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
        u.id,
        b.id,
        m.uid,
        b.address,
        m.subject,
        ...result.values,
        now(),
      );
  });
  drain();
}
const running = new Map<number, Promise<void>>();
export function check(b: Box) {
  const old = running.get(b.id);
  if (old) return old;
  const task = (async () => {
    let error = null;
    try {
      for (const msg of await receive(b)) record(b, msg);
    } catch {
      disconnect(b.id);
      error = "邮箱连接或读取失败，请检查授权";
    } finally {
      running.delete(b.id);
      run(
        "UPDATE mailboxes SET last_check=?,next_check=?,last_error=? WHERE id=?",
        now(),
        now() + 5,
        error,
        b.id,
      );
    }
  })();
  running.set(b.id, task);
  return task;
}
export function schedule() {
  run("UPDATE mailboxes SET next_check=?", now());
  const tick = () => {
    for (const b of all<Box>(
      "SELECT * FROM mailboxes WHERE next_check<=? ORDER BY next_check LIMIT 20",
      now(),
    ))
      void check(b).catch(() => console.warn("邮箱检查失败"));
  };
  tick();
  const timer = setInterval(tick, 5000);
  return () => {
    clearInterval(timer);
    for (const id of clients.keys()) disconnect(id);
  };
}
