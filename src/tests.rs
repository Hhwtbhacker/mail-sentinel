use super::*;
use std::sync::Mutex;
static ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
static SECRET: LazyLock<String> =
    LazyLock::new(|| "-2WkTWt-ZeR1ivBHrrRZlgNmDtdybNmBUA2IOxuBLDo=".into());
static OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn setting(k: &str) -> Option<String> {
    Some(match k {
        "DB_PATH" => ":memory:".into(),
        "DATA_ENCRYPTION_KEY" => SECRET.clone(),
        "SESSION_SECRET" => "local-test".into(),
        "GOOGLE_CLIENT_ID" | "GOOGLE_CLIENT_SECRET" => "mock".into(),
        "PUBLIC_ORIGIN" => ORIGIN
            .get()
            .cloned()
            .unwrap_or_else(|| "http://127.0.0.1:8010".into()),
        "COOKIE_SECURE" => "false".into(),
        _ => String::new(),
    })
}
pub fn deliver(value: &str) -> bool {
    OUT.lock().unwrap().push(value.into());
    true
}
pub fn completion(request: &V) -> V {
    assert!(!request.to_string().contains("123456"));
    let name = text(&request["tools"][0]["function"], "name");
    let args = if name == "record_draft" {
        json!({"subject":"测试主题","body":"测试正文"})
    } else {
        json!({})
    };
    let msg = if request["messages"].as_array().unwrap().last().unwrap()["role"] == "tool" {
        json!({"content":"测试回复"})
    } else {
        json!({"role":"assistant","tool_calls":[{"id":"a","type":"function","function":{"name":name,"arguments":args.to_string()}}]})
    };
    json!({"choices":[{"message":msg}],"usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}})
}
fn setup() -> Result<Database> {
    let c = Database::memory()?;
    initialize(&*c.get()?)?;
    for addr in ["a@example.org", "b@example.org"] {
        account::login(
            &c,
            &json!({"email":addr,"password":"mock-password-123"}),
            true,
        )?;
    }
    Ok(c)
}
#[test]
fn sessions() -> Result<()> {
    let c = setup()?;
    let r = account::login(
        &c,
        &json!({"email":"a@example.org","password":"mock-password-123"}),
        false,
    )?;
    let token = r.headers()["set-cookie"]
        .to_str()?
        .split(';')
        .next()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1;
    assert_eq!(account::authenticate(&*c.get()?, token)?, 1);
    account::logout(&*c.get()?, token)?;
    assert!(account::authenticate(&*c.get()?, token).is_err());
    assert_eq!(account::dec(&account::enc("测试"))?, "测试");
    Ok(())
}
#[test]
fn isolation_and_idempotency() -> Result<()> {
    let c = setup()?;
    api::handle(
        &c,
        1,
        ("POST", &["mailboxes"]),
        &json!({"provider":"qq","address":"demo@qq.com","secret":"mock-password"}),
    )?;
    assert_eq!(
        api::handle(&c, 2, ("GET", &["mailboxes"]), &V::Null)?,
        json!([])
    );
    let send = json!({"mailbox_id":1,"request_id":"abcd1234efgh5678ijkl9012","recipient":"user@example.org","subject":"test","body":"edited"});
    let route = ("POST", &["mail", "send"][..]);
    assert!(api::handle(&c, 2, route, &send).is_err());
    api::handle(&c, 1, route, &send)?;
    assert!(api::handle(&c, 1, route, &send).is_err());
    assert_eq!(*OUT.lock().unwrap(), ["edited"]);
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires Chromium and playwright-core"]
async fn browser() -> Result<()> {
    let db = Database::memory()?;
    account::login(
        &db,
        &json!({"email":"recover@example.org","password":"original-1234"}),
        true,
    )?;
    let code = recovery::issue(&db, "recover@example.org", true)?.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    ORIGIN.set(url.clone()).unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router(db)).await.unwrap() });
    let status = tokio::process::Command::new("node")
        .arg("tests/browser.mjs")
        .arg(url)
        .arg(code)
        .status()
        .await?;
    server.abort();

    assert!(status.success());
    assert_eq!(*OUT.lock().unwrap(), ["人工修改"]);
    Ok(())
}
#[test]
fn oauth_state_and_refresh() -> Result<()> {
    let c = setup()?;
    let r = oauth::start(
        &*c.get()?,
        1,
        "google",
        &json!({"address":"test@gmail.com"}),
    )?;
    let url = reqwest::Url::parse(text(&r, "url"))?;
    let state = url
        .query_pairs()
        .find(|(k, _)| k == "state")
        .unwrap()
        .1
        .to_string();
    let query = HashMap::from([("state".into(), state), ("code".into(), "mock".into())]);
    oauth::callback(&c, "google", &query)?;
    assert!(oauth::callback(&c, "google", &query).is_err());
    let row = one(&*c.get()?, "SELECT * FROM mailboxes", [])?;
    assert_eq!(account::dec(text(&row, "secret"))?, "first");
    assert_eq!(oauth::refresh(&c, &row)?, "mock-access");
    assert_eq!(
        account::dec(text(
            &one(&*c.get()?, "SELECT secret FROM mailboxes", [])?,
            "secret"
        ))?,
        "rotated"
    );
    Ok(())
}

// Generated with Python cryptography and argon2-cffi from synthetic test data.
#[test]
fn python_fixtures() -> Result<()> {
    assert_eq!(
        account::dec(
            "gAAAAABrL5Mh8Ixf8mjpnKwNiBCIrouT0ZLq5zxQ2PscS-XljRWR_xTaRELh-KLX65Ujeo9bemTpty5x2JBMvHbpPrdHMpnpUg=="
        )?,
        "互读测试"
    );
    let c = Database::memory()?;
    c.get()?.execute("INSERT INTO users(email,password_hash,created_at) VALUES('fixture@example.org',?,0)",["$argon2id$v=19$m=65536,t=3,p=4$9PrPqTwOX8s0KErp6kQKlg$7v0jyBajFu3iraUIlbtW1bpj4SoeWKzU0RUufaTIdAM"])?;
    account::login(
        &c,
        &json!({"email":"fixture@example.org","password":"synthetic-password-123"}),
        false,
    )?;
    Ok(())
}
