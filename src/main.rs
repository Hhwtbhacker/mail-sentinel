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
mod database;
#[cfg(test)]
use database::initialize;
use database::{Database, one, rows};
mod account;
mod agent;
mod api;
mod mail;
mod oauth;
mod push;
mod recovery;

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
    axum::extract::State(db): axum::extract::State<Database>,
    method: Method,
    Path(path): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let task = tokio::task::spawn_blocking(move || -> Result<Response> {
        let b = if body.is_empty() {
            V::Null
        } else {
            serde_json::from_slice(&body).map_err(|_| ApiError(422, "请求格式无效"))?
        };
        let segments = path.split('/').collect::<Vec<_>>();
        let route = (method.as_str(), segments.as_slice());
        if let ("GET", ["oauth", p, "callback"]) = route {
            let url = if oauth::callback(&db, p, &q).is_ok() {
                "/?oauth=success"
            } else {
                "/?oauth=failed"
            };
            return Ok(Redirect::temporary(url).into_response());
        }
        if let ("POST", ["register" | "login"]) = route {
            return account::login(&db, &b, path == "register");
        }
        if let ("POST", ["password", action @ ("forgot" | "reset")]) = route {
            recovery::handle(&db, action, &b)?;
            return Ok(Json(json!({"ok":true})).into_response());
        }
        let token = account::token(&headers, &method)?;
        if route == ("POST", &["logout"][..]) {
            return account::logout(&*db.get()?, &token);
        }
        let id = account::authenticate(&*db.get()?, &token)?;
        Ok(Json(api::handle(&db, id, route, &b)?).into_response())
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
    let db = Database::open()?;
    if std::env::args().nth(1).as_deref() == Some("reset-code") {
        let address = account::email(&std::env::args().nth(2).context("请提供注册邮箱")?)?;
        let code = recovery::issue(&db, &address, true)?.context("当前数据库中没有这个注册邮箱")?;
        println!("一次性重置码（10 分钟有效） {code}");
        return Ok(());
    }
    let app = router(db.clone());
    let listener = tokio::net::TcpListener::bind(
        std::env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8000".into()),
    )
    .await?;
    println!("http://{}", listener.local_addr()?);
    mail::schedule(db);
    axum::serve(listener, app).await?;
    Ok(())
}

fn router(db: Database) -> Router {
    Router::new()
        .route("/health", get(|| async { Json(json!({"ok":true})) }))
        .route("/api/{*path}", axum::routing::any(dispatch))
        .route_service("/", ServeFile::new("web/index.html"))
        .nest_service("/assets", ServeDir::new("web"))
        .with_state(db)
}
#[cfg(test)]
mod tests;
