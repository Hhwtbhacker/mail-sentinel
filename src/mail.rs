use super::*;
#[cfg(not(test))]
use lettre::{Message, SmtpTransport, Transport, transport::smtp::authentication::Credentials};
use mailparse::{DispositionType, MailHeaderMap, ParsedMail};
use regex::Regex;
use std::{
    collections::HashSet,
    net::{TcpStream, ToSocketAddrs},
    sync::Mutex,
};
type Session = imap::Session<native_tls::TlsStream<TcpStream>>;
static CLIENTS: LazyLock<Mutex<HashMap<i64, Session>>> = LazyLock::new(Default::default);
static RUNNING: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);
static AI: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
pub fn disconnect(k: i64) {
    CLIENTS.lock().unwrap().remove(&k);
}
struct Xoauth(String);
impl imap::Authenticator for Xoauth {
    type Response = String;
    fn process(&self, challenge: &[u8]) -> String {
        if challenge.is_empty() {
            self.0.clone()
        } else {
            String::new()
        }
    }
}
fn connect(db: &Database, b: &V) -> Result<Session> {
    let p = text(b, "provider");
    let host = match p {
        "qq" => "imap.qq.com",
        "google" => "imap.gmail.com",
        "microsoft" => "outlook.office365.com",
        _ => anyhow::bail!("provider"),
    };
    let timeout = Duration::from_secs(20);
    let socket = (host, 993)
        .to_socket_addrs()?
        .find_map(|a| TcpStream::connect_timeout(&a, timeout).ok())
        .context("imap")?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    let mut client = imap::Client::new(native_tls::TlsConnector::new()?.connect(host, socket)?);
    client.read_greeting()?;
    let addr = text(b, "address");
    let mut session = if p == "qq" {
        client.login(addr, account::dec(text(b, "secret"))?)
    } else {
        let token = oauth::refresh(db, b)?;
        client.authenticate(
            "XOAUTH2",
            &Xoauth(format!("user={addr}\x01auth=Bearer {token}\x01\x01")),
        )
    }
    .map_err(|(e, _)| e)?;
    session.examine("INBOX")?;
    Ok(session)
}
fn preview(m: &ParsedMail, mime: &str) -> Option<String> {
    if m.get_content_disposition().disposition == DispositionType::Attachment {
        return None;
    }
    if m.ctype.mimetype == mime {
        let raw = m.get_body().ok()?;
        let body = if mime == "text/html" {
            html2text::from_read(raw.as_bytes(), 2000).ok()?
        } else {
            raw
        };
        return Some(clip(
            &body.split_whitespace().collect::<Vec<_>>().join(" "),
            2000,
        ));
    }
    m.subparts.iter().find_map(|p| preview(p, mime))
}
fn verification(subject: &str, body: &str) -> Option<String> {
    static SUBJECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)验证码|校验码|动态码|一次性密码|登录代码|认证码|身份验证|电子邮件验证|verification code|security code|one.time code|otp code|login code|sign.in code|guard code|passcode|2fa").unwrap()
    });
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:验证码|校验码|动态码|登录代码|认证码|verification code|security code|one.time code|login code|sign.in code|guard code|passcode|otp(?: code)?)\s*(?:为|是|[:：#-]|is)?\s*([a-z0-9]{4,8})(?:[^a-z0-9]|$)").unwrap()
    });
    let body = body.trim();
    if (4..=8).contains(&body.len()) && body.bytes().all(|b| b.is_ascii_digit()) {
        return Some(format!("验证码：{body}"));
    }
    if let Some(cap) = CODE.captures(&format!("{subject} {body}"))
        && cap[1].bytes().any(|v| v.is_ascii_digit())
    {
        return Some(format!("验证码：{}", &cap[1]));
    }
    if !SUBJECT.is_match(subject) {
        return None;
    }
    let nums: Vec<_> = body
        .split_whitespace()
        .filter(|s| !s.contains("://"))
        .flat_map(|s| s.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|s| (6..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    Some(if nums.len() == 1 {
        format!("验证码：{}", nums[0])
    } else {
        "验证邮件未找到明确的验证码，请在原邮箱核实".into()
    })
}
fn record(db: &Database, b: &V, uid: &str, raw: &[u8]) -> Result<()> {
    let k = b["id"].as_i64().context("box")?;
    let id = b["user_id"].as_i64().context("user")?;
    let user = one(
        &*db.get()?,
        "SELECT body_summary_enabled,api_key IS NOT NULL has_key FROM users WHERE id=?",
        [id],
    )?;
    let m = mailparse::parse_mail(raw)?;
    let header = |key| clip(&m.headers.get_first_value(key).unwrap_or_default(), 300);
    let mut subject = header("Subject");
    if subject.is_empty() {
        subject = "（无主题）".into()
    }
    // Never forward our recovery secret to reminders, Web Push or the model.
    if subject.contains(recovery::SUBJECT) {
        db.get()?.execute(
            "INSERT OR IGNORE INTO processed_messages VALUES(?,?)",
            params![k, uid],
        )?;
        return Ok(());
    }
    let sender = header("From");
    let body = preview(&m, "text/plain")
        .or_else(|| preview(&m, "text/html"))
        .unwrap_or_default();
    let otp = verification(&subject, &body);
    let enabled = user["body_summary_enabled"] == 1;
    let (priority, reason) = if otp.is_some() {
        ("high", "新验证码邮件，请及时核对")
    } else {
        ("normal", "收到新邮件")
    };
    let summary = otp.clone().unwrap_or_else(|| {
        if enabled && !body.is_empty() {
            clip(&body, 100)
        } else {
            "新邮件，点击查看原文".into()
        }
    });
    let mut c = db.get()?;
    let tx = c.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO processed_messages VALUES(?,?)",
        params![k, uid],
    )?;
    let added=tx.execute("INSERT OR IGNORE INTO reminders(user_id,mailbox_id,uid,sender,subject,reason,priority,created_at,summary) VALUES(?,?,?,?,?,?,?,?,?)",params![id,k,uid,sender,subject,reason,priority,now(),summary])?;
    tx.commit()?;
    drop(c);
    if added == 0 {
        return Ok(());
    }
    let addr = text(b, "address").to_owned();
    if !env("VAPID_PRIVATE_KEY").is_empty() {
        let payload = json!({"title":subject,"body":format!("收件邮箱：{addr}\n{summary}")});
        let pool = db.clone();
        tokio::task::spawn_blocking(move || push::notify(pool, id, payload));
    }
    if otp.is_none() && user["has_key"] == 1 {
        let mut msg = json!({"uid":uid,"sender":sender,"subject":subject,"date":header("Date")});
        if enabled {
            msg["body_preview"] = json!(body)
        }
        let pool = db.clone();
        tokio::spawn(async move {
            let _permit = AI.acquire().await.unwrap();
            let _ =
                tokio::task::spawn_blocking(move || agent::enrich(&pool, id, k, &addr, msg)).await;
        });
    }
    Ok(())
}
fn receive(db: &Database, b: &V, k: i64) -> Result<()> {
    let cached = CLIENTS.lock().unwrap().remove(&k);
    let mut session = match cached {
        Some(s) => s,
        None => connect(db, b)?,
    };
    let mut ids: Vec<_> = session.uid_search("ALL")?.into_iter().collect();
    ids.sort_unstable();
    // Reuse one statement for the entire UID window, then release the connection before IMAP.
    let pending = {
        let c = db.get()?;
        let mut seen =
            c.prepare_cached("SELECT 1 FROM processed_messages WHERE mailbox_id=? AND uid=?")?;
        let mut pending = Vec::new();
        for uid in ids.iter().rev().take(100) {
            let u = uid.to_string();
            if !seen.exists(params![k, u])? {
                pending.push(u);
            }
        }
        pending
    };
    for u in pending {
        let stamps = session.uid_fetch(&u, "(INTERNALDATE)")?;
        let Some(stamp) = stamps.iter().find_map(|v| v.internal_date()) else {
            continue;
        };
        if !(now() - 172800..=now() + 3600).contains(&stamp.timestamp()) {
            db.get()?.execute(
                "INSERT OR IGNORE INTO processed_messages VALUES(?,?)",
                params![k, u],
            )?;
            continue;
        }
        let messages = session.uid_fetch(&u, "(BODY.PEEK[]<0.32768>)")?;
        if let Some(raw) = messages.iter().find_map(|v| v.body()) {
            record(db, b, &u, raw)?;
        }
    }
    if b["provider"] == "qq"
        && db
            .get()?
            .prepare_cached("SELECT 1 FROM mailboxes WHERE id=?")?
            .exists([k])?
    {
        CLIENTS.lock().unwrap().insert(k, session);
    } else {
        let _ = session.logout();
    }
    Ok(())
}
pub fn check(db: Database, b: V) -> Result<()> {
    let k = b["id"].as_i64().context("box")?;
    if !RUNNING.lock().unwrap().insert(k) {
        return Ok(());
    }
    let err = if cfg!(test) {
        record(
            &db,
            &b,
            "42",
            b"Subject: Verification Code\r\nFrom: test@example.org\r\n\r\n123456",
        )
    } else {
        receive(&db, &b, k)
    }
    .err()
    .map(|_| "邮箱连接或读取失败，请检查授权");
    let result = db.get().and_then(|c| {
        Ok(c.execute(
            "UPDATE mailboxes SET last_check=?,next_check=?,last_error=? WHERE id=?",
            params![now(), now() + 5, err, k],
        )?)
    });
    RUNNING.lock().unwrap().remove(&k);
    result?;
    Ok(())
}
pub fn schedule(db: Database) {
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(5));
        loop {
            timer.tick().await;
            let pool = db.clone();
            let due = tokio::task::spawn_blocking(move || {
                rows(
                    &*pool.get()?,
                    "SELECT * FROM mailboxes WHERE next_check<=? ORDER BY next_check LIMIT 20",
                    [now()],
                )
            })
            .await;
            if let Ok(Ok(boxes)) = due {
                for b in boxes {
                    let pool = db.clone();
                    tokio::task::spawn_blocking(move || check(pool, b));
                }
            }
        }
    });
}
#[cfg(not(test))]
fn smtp(sender: &V, to: &str, subject: &str, body: &str) -> Result<()> {
    let from = text(sender, "address");
    let email = Message::builder()
        .from(from.parse()?)
        .to(to.parse()?)
        .subject(subject)
        .body(body.to_owned())?;
    SmtpTransport::relay("smtp.qq.com")?
        .port(465)
        .credentials(Credentials::new(
            from.into(),
            account::dec(text(sender, "secret"))?,
        ))
        .timeout(Some(Duration::from_secs(25)))
        .build()
        .send(&email)?;
    Ok(())
}
pub fn send(db: &Database, id: i64, b: &V, sender: &V, to: &str) -> Result<V> {
    let subject = required(b, "subject", 1, 300)?;
    let body = required(b, "body", 1, 10000)?;
    let request = required(b, "request_id", 20, 100)?;
    if subject.contains(['\n', '\r'])
        || !request
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'-' || v == b'_')
    {
        return fail(422, "发送请求无效");
    }
    let mut c = db.get()?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if tx.query_row("SELECT count(*) FROM outbound_mail WHERE user_id=? AND created_at>? AND status IN ('pending','sent')",[id,now()-3600],|r|r.get::<_,i64>(0))?>=10{return fail(429,"每小时最多发送 10 封邮件")}
    if tx.execute("INSERT OR IGNORE INTO outbound_mail(user_id,request_id,mailbox_id,recipient,subject,status,created_at) VALUES(?,?,?,?,?,'pending',?)",params![id,request,sender["id"].as_i64(),to,subject,now()])?==0{return fail(409,"该发送请求已提交，请勿重复发送")}
    tx.commit()?;
    drop(c);
    #[cfg(test)]
    let sent = {
        assert_eq!(sender["provider"], "qq");
        tests::deliver(body)
    };
    #[cfg(not(test))]
    let sent = smtp(sender, to, subject, body).is_ok();
    db.get()?.execute(
        "UPDATE outbound_mail SET status=? WHERE user_id=? AND request_id=?",
        params![if sent { "sent" } else { "failed" }, id, request],
    )?;
    if !sent {
        return fail(502, "发送失败，请先检查发件箱");
    }
    Ok(json!({"ok":true,"sender":sender["address"],"recipient":to}))
}
#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn otp() {
        assert_eq!(
            verification("test", "987654").as_deref(),
            Some("验证码：987654")
        );
        assert_eq!(
            verification("验证码：A12BCD", "").as_deref(),
            Some("验证码：A12BCD")
        );
        assert!(verification("普通邮件", "订单 123456 会议").is_none());
    }
    #[test]
    fn process_once() -> Result<()> {
        let db = Database::memory()?;
        db.get()?.execute_batch("INSERT INTO users(email,password_hash,created_at) VALUES('a','h',0);INSERT INTO mailboxes(user_id,address,provider,secret,next_check) VALUES(1,'a','qq','s',0);")?;
        let b = json!({"id":1,"user_id":1,"address":"a"});
        for _ in 0..2 {
            record(
                &db,
                &b,
                "1",
                b"Subject: OTP code\r\nContent-Type: text/html\r\n\r\n<b>123456</b>",
            )?;
        }
        record(
            &db,
            &b,
            "2",
            b"Subject: Mail Sentinel password reset\r\n\r\nsecret",
        )?;
        let r = rows(&*db.get()?, "SELECT summary FROM reminders", [])?;
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["summary"], "验证码：123456");
        Ok(())
    }
}
