use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use fernet::Fernet;
use sha2::{Digest, Sha256};
use std::sync::Mutex;
static FAILURES: LazyLock<Mutex<HashMap<String, Vec<i64>>>> = LazyLock::new(Default::default);
static KEY: LazyLock<Fernet> =
    LazyLock::new(|| Fernet::new(&env("DATA_ENCRYPTION_KEY")).expect("missing key"));
pub fn enc(s: &str) -> String {
    KEY.encrypt(s.as_bytes())
}
pub fn dec(s: &str) -> Result<String> {
    Ok(String::from_utf8(
        KEY.decrypt(s).map_err(|_| ApiError(500, "凭据无法解密"))?,
    )?)
}
pub fn random() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}
pub fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(env("SESSION_SECRET") + s))
}
pub fn init() -> Result<()> {
    use std::{fs::OpenOptions, io::Write};
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .write(true)
        .create_new(true)
        .open(".env")?
        .write_all(
            include_str!("../.env.example")
                .replace("\r\n", "\n")
                .replace(
                    "SESSION_SECRET=\n",
                    &format!("SESSION_SECRET={}\n", random()),
                )
                .replace(
                    "DATA_ENCRYPTION_KEY=\n",
                    &format!("DATA_ENCRYPTION_KEY={}\n", Fernet::generate_key()),
                )
                .as_bytes(),
        )?;
    Ok(())
}
pub fn email(s: &str) -> Result<String> {
    let v = s.trim().to_lowercase();
    if v.len() > 254 || v.parse::<lettre::Address>().is_err() {
        return fail(422, "邮箱地址无效");
    }
    Ok(v)
}
fn cookie(token: &str, age: i64) -> String {
    format!(
        "session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}{}",
        if env("COOKIE_SECURE") == "false" {
            ""
        } else {
            "; Secure"
        }
    )
}
pub fn password_hash(pw: &str) -> Result<String> {
    if !(12..=128).contains(&pw.chars().count()) {
        return fail(422, "密码长度应为 12 到 128 位");
    }
    Ok(Argon2::default()
        .hash_password(pw.as_bytes(), &SaltString::generate(&mut rand::rngs::OsRng))
        .map_err(|_| ApiError(500, "密码处理失败"))?
        .to_string())
}
pub fn clear_failures(address: &str) {
    FAILURES.lock().unwrap().remove(address);
}
pub fn login(db: &Database, b: &V, register: bool) -> Result<Response> {
    let address = email(text(b, "email"))?;
    let pw = text(b, "password");
    if pw.is_empty() || pw.chars().count() > 128 {
        return fail(422, "密码长度无效");
    }
    let (id, verified_hash) = if register {
        let hash = password_hash(pw)?;
        let c = db.get()?;
        if c.execute(
            "INSERT OR IGNORE INTO users(email,password_hash,created_at) VALUES(?,?,?)",
            params![address, hash, now()],
        )? == 0
        {
            return fail(409, "该账号已注册");
        }
        (c.last_insert_rowid(), hash)
    } else {
        {
            let mut map = FAILURES.lock().unwrap();
            let attempts = map.entry(address.clone()).or_default();
            attempts.retain(|t| *t > now() - 600);
            if attempts.len() >= 6 {
                return fail(429, "尝试次数过多，请稍后重试");
            }
            attempts.push(now());
        }
        let row = one(
            &*db.get()?,
            "SELECT id,password_hash FROM users WHERE email=?",
            [&address],
        )?;
        if !PasswordHash::new(text(&row, "password_hash"))
            .is_ok_and(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
        {
            return fail(401, "邮箱或密码错误");
        }
        clear_failures(&address);
        (
            row["id"].as_i64().unwrap(),
            text(&row, "password_hash").to_owned(),
        )
    };
    let t = random();
    // A concurrent password reset must also invalidate in-flight logins.
    if db.get()?.execute(
        "INSERT INTO sessions SELECT ?,id,? FROM users WHERE id=? AND password_hash=?",
        params![digest(&t), now() + 2592000, id, verified_hash],
    )? == 0
    {
        return fail(401, "请重新登录");
    }
    Ok((
        [("set-cookie", cookie(&t, 2592000))],
        Json(json!({"email":address,"token":t})),
    )
        .into_response())
}
pub fn token(h: &HeaderMap, m: &Method) -> Result<String> {
    let header = |key: &str| h.get(key).and_then(|s| s.to_str().ok()).unwrap_or("");
    if let Some(t) = header("cookie")
        .split(';')
        .find_map(|v| v.trim().strip_prefix("session="))
    {
        if m != Method::GET
            && !env("PUBLIC_ORIGIN").is_empty()
            && header("origin") != env("PUBLIC_ORIGIN").trim_end_matches('/')
        {
            return fail(403, "请求来源不匹配");
        }
        return Ok(t.into());
    }
    Ok(header("authorization")
        .strip_prefix("Bearer ")
        .unwrap_or("")
        .trim()
        .into())
}
pub fn authenticate(c: &Connection, t: &str) -> Result<i64> {
    one(
        c,
        "SELECT user_id FROM sessions WHERE token_hash=? AND expires_at>?",
        params![digest(t), now()],
    )?["user_id"]
        .as_i64()
        .context(ApiError(401, "请先登录"))
}
pub fn logout(c: &Connection, t: &str) -> Result<Response> {
    c.execute("DELETE FROM sessions WHERE token_hash=?", [digest(t)])?;
    Ok(([("set-cookie", cookie("", 0))], Json(json!({"ok":true}))).into_response())
}
