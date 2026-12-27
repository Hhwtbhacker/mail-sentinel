PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY, email TEXT UNIQUE NOT NULL,
  password_hash TEXT NOT NULL, api_key TEXT, created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS mailboxes (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider TEXT NOT NULL, address TEXT NOT NULL, secret TEXT NOT NULL,
  interval_minutes INTEGER NOT NULL DEFAULT 30, next_check INTEGER NOT NULL,
  last_check INTEGER, last_error TEXT,
  UNIQUE(user_id, provider, address)
);
CREATE TABLE IF NOT EXISTS reminders (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
  uid TEXT NOT NULL, sender TEXT NOT NULL, subject TEXT NOT NULL,
  reason TEXT NOT NULL, priority TEXT NOT NULL, created_at INTEGER NOT NULL,
  read_at INTEGER, UNIQUE(mailbox_id, uid)
);
CREATE TABLE IF NOT EXISTS processed_messages (
  mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
  uid TEXT NOT NULL, PRIMARY KEY(mailbox_id, uid)
);
CREATE TABLE IF NOT EXISTS oauth_states (
  state_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  provider TEXT NOT NULL, address TEXT NOT NULL, expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS push_subscriptions (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  endpoint TEXT UNIQUE NOT NULL, payload TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS token_usage (
  id INTEGER PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  mailbox_id INTEGER NOT NULL, uid TEXT NOT NULL,
  address TEXT NOT NULL, subject TEXT NOT NULL,
  input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER,
  created_at INTEGER NOT NULL,
  UNIQUE(mailbox_id, uid)
);
CREATE INDEX IF NOT EXISTS idx_token_usage_user_time ON token_usage(user_id, created_at);
CREATE TABLE IF NOT EXISTS chat_messages (
  id INTEGER PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK(role IN ('user','assistant')),
  content TEXT NOT NULL,
  model TEXT, effort TEXT,
  input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_chat_messages_user_id ON chat_messages(user_id,id);
CREATE TABLE IF NOT EXISTS draft_usage (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER, created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS outbound_mail (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  request_id TEXT NOT NULL, mailbox_id INTEGER NOT NULL,
  recipient TEXT NOT NULL, subject TEXT NOT NULL,
  status TEXT NOT NULL, created_at INTEGER NOT NULL,
  UNIQUE(user_id,request_id)
);
CREATE INDEX IF NOT EXISTS idx_outbound_mail_user_time ON outbound_mail(user_id,created_at);

-- Match the dashboard's per-user ORDER BY / LIMIT queries.
CREATE INDEX IF NOT EXISTS idx_reminders_user_time ON reminders(user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_usage_user_time_id ON token_usage(user_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_mailboxes_due ON mailboxes(next_check);
CREATE INDEX IF NOT EXISTS idx_draft_usage_user_time ON draft_usage(user_id, created_at);
CREATE TABLE IF NOT EXISTS password_resets (
  user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  code_hash TEXT NOT NULL, expires_at INTEGER NOT NULL
);
