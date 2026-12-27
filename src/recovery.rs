use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use lettre::{Message, SmtpTransport, Transport, transport::smtp::authentication::Credentials};
use rusqlite::OptionalExtension;

pub const SUBJECT: &str = "Mail Sentinel password reset";
static SENDS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

fn hash(code: &str) -> String {
    account::digest(&format!("password-reset:{code}"))
}

pub fn issue(db: &Database, address: &str, force: bool) -> Result<Option<String>> {
    let code = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>());
    let n = db.get()?.execute(
        "INSERT INTO password_resets(user_id,code_hash,expires_at)
         SELECT id,?1,?2 FROM users WHERE email=?3
         ON CONFLICT(user_id) DO UPDATE SET code_hash=excluded.code_hash,expires_at=excluded.expires_at
         WHERE ?4 OR password_resets.expires_at<=?5",
        params![hash(&code),now()+600,address,force,now()])?;
    Ok((n == 1).then_some(code))
}

fn request(db: &Database, address: String) -> Result<()> {
    let host = env("RESET_SMTP_HOST");
    let user = env("RESET_SMTP_USER");
    let pass = env("RESET_SMTP_PASSWORD");
    if host.is_empty() || user.is_empty() || pass.is_empty() {
        return fail(503, "本站未配置重置邮件，请联系管理员获取重置码");
    }
    let permit = SENDS
        .try_acquire()
        .map_err(|_| ApiError(429, "发信繁忙，请稍后重试"))?;
    let pool = db.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let Ok(code) = issue(&pool, &address, false) else {
            eprintln!("无法生成重置码");
            return;
        };
        let Some(code) = code else { return };
        let send = || -> Result<()> {
            let message=Message::builder().from(user.parse()?).to(address.parse()?)
                .subject(SUBJECT)
                .body(format!("邮箱总管的一次性重置码为\r\n\r\n{code}\r\n\r\n请在 10 分钟内回到登录页重置密码。请勿转发。如非本人操作，请忽略此邮件。"))?;
            SmtpTransport::relay(&host)?
                .port(465)
                .credentials(Credentials::new(user, pass))
                .timeout(Some(Duration::from_secs(20)))
                .build()
                .send(&message)?;
            Ok(())
        };
        if send().is_err() {
            eprintln!("重置邮件发送失败，请检查 SMTP 配置");
            // Keep the cooldown even on delivery failure.
        }
    });
    Ok(())
}

fn reset(db: &Database, address: &str, code: &str, password: &str) -> Result<()> {
    let invalid = || ApiError(400, "重置码无效或已过期");
    if code.len() != 22 {
        return Err(invalid().into());
    }
    let digest = hash(code);
    let id: i64 = db
        .get()?
        .query_row(
            "SELECT user_id FROM password_resets JOIN users ON users.id=user_id
         WHERE email=? AND code_hash=? AND expires_at>?",
            params![address, digest, now()],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(invalid)?;
    let password_hash = account::password_hash(password)?;
    let mut c = db.get()?;
    let tx = c.transaction()?;
    if tx.execute(
        "DELETE FROM password_resets WHERE user_id=? AND code_hash=? AND expires_at>?",
        params![id, digest, now()],
    )? != 1
    {
        return Err(invalid().into());
    }
    tx.execute(
        "UPDATE users SET password_hash=? WHERE id=?",
        params![password_hash, id],
    )?;
    tx.execute("DELETE FROM sessions WHERE user_id=?", [id])?;
    tx.execute("DELETE FROM oauth_states WHERE user_id=?", [id])?;
    tx.execute("DELETE FROM push_subscriptions WHERE user_id=?", [id])?;
    tx.commit()?;
    account::clear_failures(address);
    Ok(())
}

pub fn handle(db: &Database, action: &str, b: &V) -> Result<()> {
    let address = account::email(text(b, "email"))?;
    match action {
        "forgot" => request(db, address),
        "reset" => reset(db, &address, text(b, "code").trim(), text(b, "password")),
        _ => fail(404, "未知操作"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_is_scoped_expires_and_revokes_sessions() -> Result<()> {
        let db = Database::memory()?;
        let address = "reset@example.org";
        let old = json!({"email":address,"password":"old-password-123"});
        account::login(&db, &old, true)?;
        account::login(&db, &old, false)?;
        assert!(issue(&db, "absent@example.org", false)?.is_none());
        let code = issue(&db, address, false)?.unwrap();
        assert!(issue(&db, address, false)?.is_none());
        let new = "another-password";
        assert!(reset(&db, address, &code, "short").is_err());
        assert!(reset(&db, "other@example.org", &code, new).is_err());
        db.get()?
            .execute("UPDATE password_resets SET expires_at=0", [])?;
        assert!(reset(&db, address, &code, new).is_err());
        let replacement = issue(&db, address, false)?.unwrap();
        let current = issue(&db, address, true)?.unwrap();
        assert!(reset(&db, address, &replacement, new).is_err());
        reset(&db, address, &current, new)?;
        assert!(!db.get()?.prepare("SELECT 1 FROM sessions")?.exists([])?);
        assert!(reset(&db, address, &current, new).is_err());
        assert!(account::login(&db, &old, false).is_err());
        account::login(&db, &json!({"email":address,"password":new}), false)?;
        Ok(())
    }
}
