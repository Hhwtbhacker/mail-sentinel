use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use web_push_native::{
    Auth, WebPushBuilder, jwt_simple::algorithms::ES256KeyPair, p256::PublicKey,
};
fn builder(b: &V) -> Result<WebPushBuilder> {
    let endpoint = required(b, "endpoint", 1, 2000)?;
    let url = reqwest::Url::parse(endpoint)?;
    let host = url.host_str().context("host")?;
    anyhow::ensure!(
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && (matches!(
                host,
                "fcm.googleapis.com" | "updates.push.services.mozilla.com" | "web.push.apple.com"
            ) || host.ends_with(".push.apple.com")
                || host.ends_with(".notify.windows.com")
                || host.ends_with(".push.services.mozilla.com"))
    );
    let decode = |k| URL_SAFE_NO_PAD.decode(text(&b["keys"], k));
    let auth = decode("auth")?;
    anyhow::ensure!(auth.len() == 16);
    Ok(WebPushBuilder::new(
        endpoint.parse()?,
        PublicKey::from_sec1_bytes(&decode("p256dh")?).map_err(|_| ApiError(422, "公钥无效"))?,
        Auth::clone_from_slice(&auth),
    ))
}
pub fn subscribe(c: &Connection, id: i64, b: &V) -> Result<()> {
    builder(b).map_err(|_| ApiError(422, "订阅无效"))?;
    c.execute("INSERT INTO push_subscriptions(user_id,endpoint,payload) VALUES(?,?,?) ON CONFLICT(endpoint) DO UPDATE SET user_id=excluded.user_id,payload=excluded.payload",params![id,text(b,"endpoint"),b.to_string()])?;
    Ok(())
}
pub fn notify(db: Database, id: i64, payload: V) -> Result<()> {
    let raw = env("VAPID_PRIVATE_KEY");
    if raw.is_empty() {
        return Ok(());
    }
    let key = signing_key(&raw)?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    let subscriptions = rows(
        &*db.get()?,
        "SELECT payload FROM push_subscriptions WHERE user_id=?",
        [id],
    )?;
    for r in subscriptions {
        let sub = serde_json::from_str(text(&r, "payload"))?;
        let Ok(b) = builder(&sub) else { continue };
        let req = b
            .with_vapid(&key, &env("VAPID_SUBJECT"))
            .build(payload.to_string().into_bytes())?;
        let (parts, body) = req.into_parts();
        let _ = client
            .post(parts.uri.to_string())
            .headers(parts.headers)
            .body(body)
            .send();
    }
    Ok(())
}

fn signing_key(raw: &str) -> Result<ES256KeyPair> {
    let bytes = URL_SAFE_NO_PAD.decode(raw.trim_end_matches('='))?;
    // Old generate_keys.py used PKCS#8 DER. Check length before loading a raw scalar.
    Ok(if bytes.len() == 32 {
        ES256KeyPair::from_bytes(&bytes)?
    } else {
        ES256KeyPair::from_der(&bytes)?
    })
}
#[test]
fn accepts_legacy_and_raw_vapid_keys() -> Result<()> {
    let pair = ES256KeyPair::generate();
    for key in [pair.to_bytes(), pair.to_der()?] {
        let loaded = signing_key(&URL_SAFE_NO_PAD.encode(key))?;
        assert_eq!(loaded.public_key().to_bytes(), pair.public_key().to_bytes());
    }
    Ok(())
}
