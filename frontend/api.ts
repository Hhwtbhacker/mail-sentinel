interface Account {
  email: string;
  has_api_key: boolean;
  body_summary_enabled: boolean;
  oauth_google: boolean;
  oauth_microsoft: boolean;
  push_public_key: string;
}
interface Mailbox {
  id: number;
  address: string;
  provider: "qq" | "google" | "microsoft";
  last_check: number | null;
  last_error: string | null;
}
interface UsageEntry {
  subject: string;
  address: string;
  created_at: number;
  input_tokens: number | null;
  output_tokens: number | null;
  total_tokens: number | null;
}
interface Reminder extends UsageEntry {
  id: number;
  sender: string;
  summary: string | null;
  reason: string;
  priority: "high" | "normal" | "low";
  read_at: number | null;
  mail_url: string;
}
interface ChatMessage {
  role: "user" | "assistant";
  content: string;
  model: string | null;
  total_tokens: number | null;
}
interface Draft {
  sender: string;
  recipient: string;
  subject: string;
  body: string;
  usage: { total_tokens: number } | null;
}
interface Queries {
  "/api/me": Account;
  "/api/mailboxes": Mailbox[];
  "/api/reminders": Reminder[];
  "/api/chat": ChatMessage[];
  "/api/usage": { total_tokens: number; today_tokens: number; items: UsageEntry[] };
}
type ModelOptions = { model: string; effort: string };
type Writes = {
  "/api/logout": undefined;
  "/api/chat": ModelOptions & { message: string };
  "/api/mail/draft": ModelOptions & { mailbox_id: number; recipient: string; prompt: string };
  "/api/mail/send": {
    mailbox_id: number;
    recipient: string;
    subject: string;
    body: string;
    request_id: string;
  };
  "/api/mailboxes": { provider: "qq"; address: string; secret: string; interval_minutes: number };
  "/api/reminders/read-all": undefined;
  "/api/push": PushSubscriptionJSON;
} & Record<"/api/register" | "/api/login", { email: string; password: string }> &
  Record<`/api/oauth/${"google" | "microsoft"}/start`, { address: string }> &
  Record<`/api/mailboxes/${number}/check` | `/api/reminders/${number}/read`, undefined>;

type WriteResponse<P> = P extends "/api/mail/draft"
  ? Draft
  : P extends "/api/reminders/read-all"
    ? { updated: number }
    : P extends `/api/oauth/${string}/start`
      ? { url: string }
      : unknown;

function api<P extends keyof Queries>(path: P): Promise<Queries[P]>;
function api<P extends keyof Writes>(
  path: P,
  method: "POST",
  ...payload: Writes[P] extends undefined ? [] : [Writes[P]]
): Promise<WriteResponse<P>>;
function api(path: `/api/mailboxes/${number}`, method: "DELETE"): Promise<unknown>;
function api(path: "/api/settings/api-key", method: "PUT", body: { api_key: string }): Promise<unknown>;
function api(
  path: "/api/settings/body-summary",
  method: "PUT",
  body: { enabled: boolean },
): Promise<unknown>;
async function api(path: string, method = "GET", body?: unknown): Promise<unknown> {
  const r = await fetch(path, {
    method,
    credentials: "same-origin",
    headers: body ? { "Content-Type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.detail || "请求失败");
  return data;
}
