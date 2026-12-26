use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use rusqlite::{Connection, params};
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tower_http::services::{ServeDir, ServeFile};
mod account;
mod agent;
mod api;
mod mail;
mod oauth;
mod push;

fn env(k: &str) -> String {
    #[cfg(test)]
    if let Some(v) = tests::setting(k) {
        return v;
    }
    std::env::var(k).unwrap_or_default()
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn text<'a>(b: &'a V, k: &str) -> &'a str {
    b[k].as_str().unwrap_or("")
}
fn required<'a>(b: &'a V, k: &str, min: usize, max: usize) -> Result<&'a str> {
    let s = text(b, k).trim();
    if !(min..=max).contains(&s.chars().count()) {
        return fail(422, "参数无效");
    }
    Ok(s)
}
fn db() -> Result<Connection> {
    let path = env("DB_PATH");
    let path = if path.is_empty() {
        "data/app.db"
    } else {
        &path
    };
    let c = Connection::open(path)?;
    c.busy_timeout(Duration::from_secs(30))?;
    c.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(c)
}
fn initialize(c: &Connection) -> Result<()> {
    c.execute_batch(include_str!("schema.sql"))?;
    for (t, k, def) in [
        (
            "users",
            "body_summary_enabled",
            "INTEGER NOT NULL DEFAULT 0",
        ),
        ("reminders", "summary", "TEXT"),
    ] {
        if c.query_row(
            &format!("SELECT count(*) FROM pragma_table_info('{t}') WHERE name=?"),
            [k],
            |r| r.get::<_, i64>(0),
        )? == 0
        {
            c.execute_batch(&format!("ALTER TABLE {t} ADD COLUMN {k} {def}"))?
        }
    }
    Ok(())
}
fn rows(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<Vec<V>> {
    use rusqlite::types::ValueRef::*;
    let mut stmt = c.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut result = vec![];
    let mut query = stmt.query(p)?;
    while let Some(r) = query.next()? {
        let mut obj = json!({});
        for (i, k) in names.iter().enumerate() {
            obj[k] = match r.get_ref(i)? {
                Integer(x) => json!(x),
                Text(x) => json!(String::from_utf8_lossy(x)),
                Real(x) => json!(x),
                _ => V::Null,
            }
        }
        result.push(obj)
    }
    Ok(result)
}
fn one(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<V> {
    Ok(rows(c, sql, p)?.into_iter().next().unwrap_or_default())
}
#[derive(Debug)]
struct ApiError(u16, &'static str);
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.1)
    }
}
impl std::error::Error for ApiError {}
fn fail<T>(code: u16, msg: &'static str) -> Result<T> {
    Err(ApiError(code, msg).into())
}
fn error(e: anyhow::Error) -> Response {
    let ApiError(code, msg) = e
        .downcast_ref::<ApiError>()
        .unwrap_or(&ApiError(500, "服务暂不可用"));
    (
        StatusCode::from_u16(*code).unwrap(),
        Json(json!({"detail":msg})),
    )
        .into_response()
}
async fn dispatch(
    method: Method,
    Path(path): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let task = tokio::task::spawn_blocking(move || -> Result<Response> {
        let mut c = db()?;
        let b = if body.is_empty() {
            V::Null
        } else {
            serde_json::from_slice(&body).map_err(|_| ApiError(422, "请求格式无效"))?
        };
        let segments = path.split('/').collect::<Vec<_>>();
        let route = (method.as_str(), segments.as_slice());
        if let ("GET", ["oauth", p, "callback"]) = route {
            let url = if oauth::callback(&c, p, &q).is_ok() {
                "/?oauth=success"
            } else {
                "/?oauth=failed"
            };
            return Ok(Redirect::temporary(url).into_response());
        }
        if let ("POST", ["register" | "login"]) = route {
            return account::login(&c, &b, path == "register");
        }
        let token = account::token(&headers, &method)?;
        if route == ("POST", &["logout"][..]) {
            return account::logout(&c, &token);
        }
        let id = account::authenticate(&c, &token)?;
        Ok(Json(api::handle(&mut c, id, route, &b)?).into_response())
    })
    .await;
    task.unwrap_or_else(|_| fail(500, "服务暂不可用"))
        .unwrap_or_else(error)
}
#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("init") {
        return account::init();
    }
    dotenvy::dotenv().ok();
    anyhow::ensure!(
        !env("SESSION_SECRET").is_empty()
            && fernet::Fernet::new(&env("DATA_ENCRYPTION_KEY")).is_some(),
        "先执行 cargo run -- init"
    );
    std::fs::create_dir_all("data")?;
    initialize(&db()?)?;
    let app = router();
    let listener = tokio::net::TcpListener::bind(
        std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8010".into()),
    )
    .await?;
    println!("http://{}", listener.local_addr()?);
    mail::schedule();
    axum::serve(listener, app).await?;
    Ok(())
}

fn router() -> Router {
    Router::new()
        .route("/health", get(|| async { Json(json!({"ok":true})) }))
        .route("/api/{*path}", axum::routing::any(dispatch))
        .route_service("/", ServeFile::new("web/index.html"))
        .nest_service("/assets", ServeDir::new("web"))
}
#[cfg(test)]
mod tests;
