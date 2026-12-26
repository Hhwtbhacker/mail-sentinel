use super::*;
use account::{email, enc};
pub fn handle(db: &Database, id: i64, route: (&str, &[&str]), b: &V) -> Result<V> {
    let lease = db.get()?;
    let c = &*lease;
    let ok = json!({"ok":true});
    let key = |s: &str| s.parse::<i64>().map_err(|_| ApiError(422, "编号无效"));
    match route {
        ("GET", ["me"]) => {
            let u = one(
                c,
                "SELECT email,api_key,body_summary_enabled FROM users WHERE id=?",
                [id],
            )?;
            let configured = |p: &str| {
                !env(&format!("{p}_CLIENT_ID")).is_empty()
                    && !env(&format!("{p}_CLIENT_SECRET")).is_empty()
            };
            Ok(
                json!({"email":u["email"],"has_api_key":!u["api_key"].is_null(),"body_summary_enabled":u["body_summary_enabled"]==1,"push_public_key":env("VAPID_PUBLIC_KEY"),"oauth_google":configured("GOOGLE"),"oauth_microsoft":configured("MICROSOFT")}),
            )
        }
        ("PUT", ["settings", "api-key"]) => {
            c.execute(
                "UPDATE users SET api_key=? WHERE id=?",
                params![enc(required(b, "api_key", 8, 300)?), id],
            )?;
            Ok(ok)
        }
        ("DELETE", ["settings", "api-key"]) => {
            c.execute(
                "UPDATE users SET api_key=NULL,body_summary_enabled=0 WHERE id=?",
                [id],
            )?;
            Ok(ok)
        }
        ("PUT", ["settings", "body-summary"]) => {
            let enabled = b["enabled"]
                .as_bool()
                .context(ApiError(422, "需要开关值"))?;
            if c.execute("UPDATE users SET body_summary_enabled=? WHERE id=? AND (?=0 OR api_key IS NOT NULL)",params![enabled,id,enabled])?==0{return fail(422,"请先设置 DeepSeek API Key")}
            Ok(json!({"enabled":enabled}))
        }
        ("GET", ["mailboxes"]) => Ok(V::Array(rows(
            c,
            "SELECT id,provider,address,interval_minutes,next_check,last_check,last_error FROM mailboxes WHERE user_id=? ORDER BY id DESC",
            [id],
        )?)),
        ("POST", ["mailboxes"]) => {
            let address = email(text(b, "address"))?;
            if text(b, "provider") != "qq"
                || !(address.ends_with("@qq.com") || address.ends_with("@foxmail.com"))
            {
                return fail(422, "QQ 邮箱地址无效");
            }
            let minutes = b
                .get("interval_minutes")
                .map_or(Some(30), V::as_i64)
                .filter(|v| (5..=1440).contains(v))
                .context(ApiError(422, "间隔无效"))?;
            if c.execute("INSERT OR IGNORE INTO mailboxes(user_id,provider,address,secret,interval_minutes,next_check) VALUES(?,'qq',?,?,?,?)",params![id,address,enc(required(b,"secret",8,300)?),minutes,now()])?==0{return fail(409,"邮箱已添加")}
            Ok(ok)
        }
        ("DELETE", ["mailboxes", n]) => {
            let k = key(n)?;
            if c.execute("DELETE FROM mailboxes WHERE id=? AND user_id=?", [k, id])? > 0 {
                mail::disconnect(k)
            }
            Ok(ok)
        }
        ("POST", ["mailboxes", n, "check"]) => {
            let k = key(n)?;
            let row = one(
                c,
                "SELECT * FROM mailboxes WHERE id=? AND user_id=?",
                [k, id],
            )?;
            if row.is_null() {
                return fail(404, "邮箱不存在");
            }
            if row["last_check"].as_i64().unwrap_or(0) > now() - 60 {
                return fail(429, "请等待一分钟后再次检查");
            }
            drop(lease);
            mail::check(db.clone(), row)?;
            Ok(ok)
        }
        ("GET", ["reminders"]) => Ok(V::Array(rows(
            c,
            "SELECT r.id,m.address,m.provider,r.sender,r.subject,r.reason,r.summary,r.priority,r.created_at,r.read_at,t.input_tokens,t.output_tokens,t.total_tokens,CASE m.provider WHEN 'google' THEN 'https://mail.google.com/mail/u/0/#inbox' WHEN 'microsoft' THEN 'https://outlook.live.com/mail/0/' ELSE 'https://mail.qq.com/' END mail_url FROM reminders r JOIN mailboxes m ON m.id=r.mailbox_id LEFT JOIN token_usage t ON t.mailbox_id=r.mailbox_id AND t.uid=r.uid WHERE r.user_id=? ORDER BY r.created_at DESC LIMIT 100",
            [id],
        )?)),
        ("POST", ["reminders", "read-all"]) => {
            let count = c.execute(
                "UPDATE reminders SET read_at=? WHERE user_id=? AND read_at IS NULL",
                [now(), id],
            )?;
            Ok(json!({"ok":true,"updated":count}))
        }
        ("POST", ["reminders", n, "read"]) => {
            c.execute(
                "UPDATE reminders SET read_at=? WHERE id=? AND user_id=?",
                [now(), key(n)?, id],
            )?;
            Ok(ok)
        }
        ("POST", ["push"]) => {
            push::subscribe(c, id, b)?;
            Ok(ok)
        }
        ("POST", ["oauth", p, "start"]) => oauth::start(c, id, p, b),
        ("GET", ["usage"]) => usage(c, id),
        ("GET", ["chat"]) => {
            let mut history = rows(
                c,
                "SELECT id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 40",
                [id],
            )?;
            history.reverse();
            Ok(V::Array(history))
        }
        ("POST", ["chat"]) => {
            drop(lease);
            agent::chat(db, id, b)
        }
        ("POST", ["mail", action @ ("draft" | "send")]) => {
            let k = b["mailbox_id"]
                .as_i64()
                .context(ApiError(422, "请选择发件箱"))?;
            let sender = one(
                c,
                "SELECT * FROM mailboxes WHERE id=? AND user_id=? AND provider='qq'",
                [k, id],
            )?;
            if sender.is_null() {
                return fail(404, "发件箱不存在");
            }
            drop(lease);
            let to = email(text(b, "recipient"))?;
            if *action == "send" {
                mail::send(db, id, b, &sender, &to)
            } else {
                agent::draft(db, id, b, text(&sender, "address"), &to)
            }
        }
        _ => fail(404, "路径不存在"),
    }
}
pub fn usage(c: &Connection, id: i64) -> Result<V> {
    let day = (now() + 28800) / 86400 * 86400 - 28800;
    let mut out = json!({"timezone":"Asia/Shanghai"});
    let (mut total, mut today) = (0, 0);
    for (table, key) in [
        ("token_usage", "mail_tokens"),
        ("chat_messages", "chat_tokens"),
        ("draft_usage", "draft_tokens"),
    ] {
        let r = one(
            c,
            &format!(
                "SELECT sum(total_tokens) total,sum(CASE WHEN created_at>=? THEN total_tokens END) today,count(*) n,count(total_tokens) measured FROM {table} WHERE user_id=?"
            ),
            [day, id],
        )?;
        let sum = r["total"].as_i64().unwrap_or(0);
        out[key] = json!(sum);
        total += sum;
        today += r["today"].as_i64().unwrap_or(0);
        if table == "token_usage" {
            out["analyzed_count"] = r["n"].clone();
            out["measured_count"] = r["measured"].clone()
        }
    }
    out["total_tokens"] = json!(total);
    out["today_tokens"] = json!(today);
    out["items"] = V::Array(rows(
        c,
        "SELECT id,address,subject,input_tokens,output_tokens,total_tokens,created_at FROM token_usage WHERE user_id=? ORDER BY created_at DESC,id DESC LIMIT 100",
        [id],
    )?);
    Ok(out)
}
