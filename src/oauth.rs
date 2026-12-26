use super::*;
use account::{dec, digest, email, enc, random};
struct Provider {
    auth: &'static str,
    token: &'static str,
    scope: &'static str,
    id: String,
    secret: String,
    callback: String,
}
fn provider(p: &str) -> Result<Provider> {
    let (auth, token, scope) = match p {
        "google" => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://mail.google.com/",
        ),
        "microsoft" => (
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            "offline_access https://outlook.office.com/IMAP.AccessAsUser.All",
        ),
        _ => return fail(404, "不支持的服务"),
    };
    let id = env(&format!("{}_CLIENT_ID", p.to_uppercase()));
    let secret = env(&format!("{}_CLIENT_SECRET", p.to_uppercase()));
    let origin = env("PUBLIC_ORIGIN");
    if id.is_empty() || secret.is_empty() || origin.is_empty() {
        return fail(503, "管理员尚未配置 OAuth");
    }
    Ok(Provider {
        auth,
        token,
        scope,
        id,
        secret,
        callback: format!("{}/api/oauth/{p}/callback", origin.trim_end_matches('/')),
    })
}
pub fn start(c: &Connection, id: i64, p: &str, b: &V) -> Result<V> {
    let cfg = provider(p)?;
    let addr = email(text(b, "address"))?;
    let state = random();
    c.execute(
        "INSERT INTO oauth_states VALUES(?,?,?,?,?)",
        params![digest(&state), id, p, addr, now() + 600],
    )?;
    let mut url = reqwest::Url::parse(cfg.auth)?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", cfg.id.as_str()),
        ("response_type", "code"),
        ("scope", cfg.scope),
        ("redirect_uri", &cfg.callback),
        ("state", &state),
        ("login_hint", &addr),
    ]);
    if p == "google" {
        url.query_pairs_mut()
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent");
    }
    Ok(json!({"url":url.as_str()}))
}
#[cfg(test)]
fn exchange(cfg: &Provider, data: [(&str, &str); 3]) -> Result<V> {
    assert!(!cfg.secret.is_empty() && cfg.token.starts_with("https://"));
    Ok(
        json!({"refresh_token":if data[0].1=="refresh_token"{"rotated"}else{"first"},"access_token":"mock-access"}),
    )
}
#[cfg(not(test))]
fn exchange(cfg: &Provider, data: [(&str, &str); 3]) -> Result<V> {
    let mut fields = vec![
        ("client_id", cfg.id.as_str()),
        ("client_secret", &cfg.secret),
    ];
    fields.extend(data);
    Ok(reqwest::blocking::Client::new()
        .post(cfg.token)
        .timeout(Duration::from_secs(20))
        .form(&fields)
        .send()?
        .error_for_status()?
        .json()?)
}
pub fn callback(db: &Database, p: &str, q: &HashMap<String, String>) -> Result<()> {
    let cfg = provider(p)?;
    anyhow::ensure!(!q.contains_key("error"));
    let row = one(
        &*db.get()?,
        "DELETE FROM oauth_states WHERE state_hash=? AND provider=? AND expires_at>? RETURNING user_id,address",
        params![digest(q.get("state").context("state")?), p, now()],
    )?;
    let id = row["user_id"].as_i64().context("state")?;
    let data = exchange(
        &cfg,
        [
            ("grant_type", "authorization_code"),
            ("code", q.get("code").context("code")?),
            ("redirect_uri", &cfg.callback),
        ],
    )?;
    db.get()?.execute("INSERT INTO mailboxes(user_id,provider,address,secret,next_check) VALUES(?,?,?,?,?) ON CONFLICT(user_id,provider,address) DO UPDATE SET secret=excluded.secret,next_check=excluded.next_check",params![id,p,text(&row,"address"),enc(required(&data,"refresh_token",1,20000)?),now()])?;
    Ok(())
}
pub fn refresh(db: &Database, b: &V) -> Result<String> {
    let cfg = provider(text(b, "provider"))?;
    let data = exchange(
        &cfg,
        [
            ("grant_type", "refresh_token"),
            ("refresh_token", &dec(text(b, "secret"))?),
            ("scope", cfg.scope),
        ],
    )?;
    if let Some(t) = data["refresh_token"].as_str() {
        db.get()?.execute(
            "UPDATE mailboxes SET secret=? WHERE id=?",
            params![enc(t), b["id"].as_i64()],
        )?;
    }
    Ok(required(&data, "access_token", 1, 20000)?.into())
}
