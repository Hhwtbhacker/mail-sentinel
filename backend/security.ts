import { createHash, randomBytes } from "node:crypto";
import { hash, verify } from "@node-rs/argon2";
import { Router, type RequestHandler } from "express";
import { z } from "zod";
import fernet from "fernet";
import { type User, now, one, run } from "./db.ts";
declare global {
  namespace Express {
    interface Request {
      account: User;
    }
  }
}
const session = process.env.SESSION_SECRET;
if (!session || !process.env.DATA_ENCRYPTION_KEY) throw Error("请先执行 npm run init");
const secret = new fernet.Secret(process.env.DATA_ENCRYPTION_KEY);
export const enc = (v: string) => new fernet.Token({ secret, ttl: 0 }).encode(v);
export const dec = (token: string) => new fernet.Token({ secret, token, ttl: 0 }).decode();
export const digest = (v: string) =>
  createHash("sha256")
    .update(session + v)
    .digest("hex");
export const random = () => randomBytes(48).toString("base64url");
export const origin = process.env.PUBLIC_ORIGIN?.replace(/\/$/, "");
export function fail(status: number, detail: string): never {
  throw Object.assign(new Error(detail), { status, detail });
}
export const email = z.string().trim().toLowerCase().max(254).email();
export const auth = Router();
const attempts = new Map<string, number[]>();
const secure = process.env.COOKIE_SECURE !== "false";
auth.post(["/register", "/login"], async (req, res) => {
  const { email: address, password } = z
    .object({ email, password: z.string().min(1).max(128) })
    .parse(req.body);
  let id: number;
  if (req.path === "/register") {
    if (password.length < 12) fail(422, "密码至少 12 位");
    const result = run(
      "INSERT OR IGNORE INTO users(email,password_hash,created_at) VALUES(?,?,?)",
      address,
      await hash(password),
      now(),
    );
    if (!result.changes) fail(409, "该账号已注册");
    id = Number(result.lastInsertRowid);
  } else {
    const recent = (attempts.get(address) || []).filter((t) => t > now() - 600);
    if (recent.length >= 6) fail(429, "尝试次数过多，请稍后重试");
    const row = one<{ id: number; password_hash: string }>(
      "SELECT id,password_hash FROM users WHERE email=?",
      address,
    );
    if (!row || !(await verify(row.password_hash, password))) {
      attempts.set(address, [...recent, now()]);
      fail(401, "邮箱或密码错误");
    }
    attempts.delete(address);
    id = row.id;
  }
  const token = random();
  run("INSERT INTO sessions VALUES(?,?,?)", digest(token), id, now() + 2592000);
  res
    .cookie("session", token, { secure, httpOnly: true, sameSite: "strict", maxAge: 2592000000 })
    .json({ email: address, token });
});
auth.use((req, res, next) => {
  if (req.cookies.session && req.method !== "GET" && origin && req.headers.origin !== origin)
    fail(403, "请求来源不匹配");
  next();
});
const tokenOf = (req: Parameters<RequestHandler>[0]): string =>
  req.cookies.session ||
  req
    .get("Authorization")
    ?.replace(/^Bearer /, "")
    .trim() ||
  "";
auth.post("/logout", (req, res) => {
  run("DELETE FROM sessions WHERE token_hash=?", digest(tokenOf(req)));
  res.clearCookie("session").json({ ok: true });
});
auth.use((req, res, next) => {
  const user = one<User>(
    "SELECT id,email,api_key,body_summary_enabled FROM users JOIN sessions ON users.id=sessions.user_id WHERE token_hash=? AND expires_at>?",
    digest(tokenOf(req)),
    now(),
  );
  if (!user) fail(401, "请先登录");
  req.account = user;
  next();
});
auth.get("/me", ({ account: u }, res) => {
  const e = process.env;
  res.json({
    email: u.email,
    has_api_key: !!u.api_key,
    body_summary_enabled: !!u.body_summary_enabled,
    push_public_key: e.VAPID_PUBLIC_KEY || "",
    oauth_google: !!(e.GOOGLE_CLIENT_ID && e.GOOGLE_CLIENT_SECRET),
    oauth_microsoft: !!(e.MICROSOFT_CLIENT_ID && e.MICROSOFT_CLIENT_SECRET),
  });
});
auth.put("/settings/api-key", (req, res) => {
  run(
    "UPDATE users SET api_key=? WHERE id=?",
    enc(z.string().trim().min(8).max(300).parse(req.body?.api_key)),
    req.account.id,
  );
  res.json({ ok: true });
});
auth.delete("/settings/api-key", (req, res) => {
  run("UPDATE users SET api_key=NULL,body_summary_enabled=0 WHERE id=?", req.account.id);
  res.json({ ok: true });
});
auth.put("/settings/body-summary", (req, res) => {
  const enabled = z.boolean().parse(req.body?.enabled);
  if (enabled && !req.account.api_key) fail(422, "请先设置 DeepSeek API Key");
  run("UPDATE users SET body_summary_enabled=? WHERE id=?", Number(enabled), req.account.id);
  res.json({ enabled });
});
