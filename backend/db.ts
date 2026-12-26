import { DatabaseSync, type SQLInputValue } from "node:sqlite";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname } from "node:path";
const path = process.env.DB_PATH || "data/app.db";
mkdirSync(dirname(path), { recursive: true });
export const db = new DatabaseSync(path);
db.exec("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;");
db.exec(readFileSync(new URL("./schema.sql", import.meta.url), "utf8"));
export const now = () => Math.floor(Date.now() / 1000);
export function all<T = Record<string, unknown>>(sql: string, ...params: SQLInputValue[]) {
  return db.prepare(sql).all(...params) as T[];
}
export function one<T>(sql: string, ...params: SQLInputValue[]) {
  return db.prepare(sql).get(...params) as T | undefined;
}
export function run(sql: string, ...params: SQLInputValue[]) {
  return db.prepare(sql).run(...params);
}
for (const [table, col, def] of [
  ["users", "body_summary_enabled", "INTEGER NOT NULL DEFAULT 0"],
  ["reminders", "summary", "TEXT"],
]) {
  if (!all("PRAGMA table_info(" + table + ")").some((r) => r.name === col))
    db.exec("ALTER TABLE " + table + " ADD COLUMN " + col + " " + def);
}
export interface User {
  id: number;
  email: string;
  api_key: string | null;
  body_summary_enabled: number;
}
export interface Box {
  id: number;
  user_id: number;
  provider: "qq" | "google" | "microsoft";
  secret: string;
  address: string;
  last_check: number | null;
}
export function usage(id: number) {
  const today = Math.floor((now() + 28800) / 86400) * 86400 - 28800;
  const stats = ["token_usage", "chat_messages", "draft_usage"].map((table) =>
    one<{ total: number; today: number; count: number; measured: number }>(
      "SELECT coalesce(sum(total_tokens),0) total,coalesce(sum(CASE WHEN created_at>=? THEN total_tokens END),0) today,count(*) count,count(total_tokens) measured FROM " +
        table +
        " WHERE user_id=?",
      today,
      id,
    )!,
  );
  return {
    analyzed_count: stats[0].count,
    measured_count: stats[0].measured,
    timezone: "Asia/Shanghai",
    mail_tokens: stats[0].total,
    chat_tokens: stats[1].total,
    draft_tokens: stats[2].total,
    total_tokens: stats.reduce((s, x) => s + x.total, 0),
    today_tokens: stats.reduce((s, x) => s + x.today, 0),
    items: all(
      "SELECT id,address,subject,input_tokens,output_tokens,total_tokens,created_at FROM token_usage WHERE user_id=? ORDER BY created_at DESC,id DESC LIMIT 100",
      id,
    ),
  };
}
