use js_sys::{Date, Reflect};
use serde_json::{Value as V, json};
use std::cell::{Cell, RefCell};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Element, Event, RequestInit, Response, window};
mod dashboard;

type Result<T> = std::result::Result<T, JsValue>;
thread_local! {
 static REGISTER:Cell<bool>=const{Cell::new(false)};
 static ACTIVE:Cell<bool>=const{Cell::new(false)};
 static DRAFT:RefCell<Option<(i64,String,String)>>=const{RefCell::new(None)};
}
fn win() -> web_sys::Window {
    window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
fn el(id: &str) -> Element {
    doc().get_element_by_id(id).unwrap()
}
fn prop(e: &Element, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(e, &k.into(), &v.into());
}
fn value(id: &str) -> String {
    let node = doc().get_element_by_id(id).unwrap_or_else(|| {
        doc()
            .query_selector(&format!("[name={id}]"))
            .unwrap()
            .unwrap()
    });
    Reflect::get(&node, &"value".into())
        .unwrap()
        .as_string()
        .unwrap_or_default()
}
fn set(id: &str, v: &str) {
    prop(&el(id), "value", v)
}
fn txt(id: &str, s: &str) {
    el(id).set_text_content(Some(s))
}
fn hidden(id: &str, v: bool) {
    let _ = el(id).class_list().toggle_with_force("hidden", v);
}
fn disabled(id: &str, v: bool) {
    prop(&el(id), "disabled", v)
}
fn toast(s: &str) {
    txt("toast", s);
    hidden("toast", false);
    let cb = Closure::once_into_js(|| hidden("toast", true));
    let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 4000);
}
fn text<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
async fn api(method: &str, path: &str, body: V) -> Result<V> {
    let init = RequestInit::new();
    init.set_method(method);
    if !body.is_null() {
        let headers = web_sys::Headers::new()?;
        headers.set("Content-Type", "application/json")?;
        init.set_headers(&headers);
        init.set_body(&body.to_string().into())
    }
    let r: Response = JsFuture::from(win().fetch_with_str_and_init(&format!("/api/{path}"), &init))
        .await?
        .dyn_into()?;
    let raw = JsFuture::from(r.text()?)
        .await?
        .as_string()
        .unwrap_or_default();
    let data: V = serde_json::from_str(&raw).map_err(|_| JsValue::from("响应格式错误"))?;
    if !r.ok() {
        return Err(text(&data, "detail").into());
    }
    Ok(data)
}
async fn get(path: &str) -> Result<V> {
    api("GET", path, V::Null).await
}
async fn post(path: &str, b: V) -> Result<V> {
    api("POST", path, b).await
}
async fn boot() -> Result<()> {
    let user = get("me").await.ok();
    ACTIVE.set(user.is_some());
    hidden("authView", user.is_some());
    hidden("dashboard", user.is_none());
    hidden("logoutBtn", user.is_none());
    if let Some(u) = user {
        txt("accountName", text(&u, "email"));
        txt(
            "keyStatus",
            if u["has_api_key"] == true {
                "已配置"
            } else {
                "未配置"
            },
        );
        prop(
            &el("summaryToggle"),
            "checked",
            u["body_summary_enabled"] == true,
        );
        disabled("googleBtn", u["oauth_google"] != true);
        disabled("microsoftBtn", u["oauth_microsoft"] != true);
        el("pushBtn").set_attribute("data-key", text(&u, "push_public_key"))?;
        dashboard::refresh().await?;
        dashboard::chat().await?;
    }
    Ok(())
}
fn switch() {
    let r = !REGISTER.get();
    REGISTER.set(r);
    for (id, a, b) in [
        ("authTitle", "创建你的账号", "欢迎回来"),
        (
            "authHint",
            "一个地方管理所有邮箱提醒",
            "登录后查看你的收件提醒",
        ),
        ("authSubmit", "创建账号", "登录"),
        ("authSwitchLead", "已有账号？", "还没有账号？"),
        ("authSwitch", "返回登录", "创建账号"),
    ] {
        txt(id, if r { a } else { b })
    }
    txt("authError", "")
}
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_namespace=window,js_name=subscribePush)]
    async fn subscribe(key: &str) -> Result<JsValue>;
}
async fn action(id: &str, target: Element) -> Result<()> {
    match id {
        "authSwitch" => switch(),
        "authForm" => {
            txt("authError", "");
            post(
                if REGISTER.get() { "register" } else { "login" },
                json!({"email":value("email"),"password":value("password")}),
            )
            .await?;
            prop(
                &doc().query_selector("[name=password]")?.unwrap(),
                "value",
                "",
            );
            boot().await?;
        }
        "logoutBtn" => {
            post("logout", V::Null).await?;
            ACTIVE.set(false);
            win().location().reload()?;
        }
        "refreshBtn" => dashboard::refresh().await?,
        "markAllRead" => {
            let r = post("reminders/read-all", V::Null).await?;
            dashboard::refresh().await?;
            toast(&format!("已将 {} 条提醒标为已阅", r["updated"]))
        }
        "mailboxForm" => {
            post("mailboxes",json!({"provider":"qq","address":value("address"),"secret":value("secret"),"interval_minutes":5})).await?;
            for name in ["address", "secret"] {
                prop(
                    &doc().query_selector(&format!("[name={name}]"))?.unwrap(),
                    "value",
                    "",
                )
            }
            prop(
                &el("mailboxForm").closest("details")?.unwrap(),
                "open",
                false,
            );
            dashboard::refresh().await?;
            toast("已添加邮箱")
        }
        "keyForm" => {
            api(
                "PUT",
                "settings/api-key",
                json!({"api_key":value("apiKey")}),
            )
            .await?;
            set("apiKey", "");
            txt("keyStatus", "已配置");
            toast("密钥已保存")
        }
        "summaryToggle" => {
            let enabled = Reflect::get(&target, &"checked".into())?
                .as_bool()
                .unwrap_or(false);
            if let Err(e) = api("PUT", "settings/body-summary", json!({"enabled":enabled})).await {
                prop(&target, "checked", !enabled);
                return Err(e);
            }
            toast(if enabled {
                "已开启：新邮件将生成智能总结"
            } else {
                "已关闭邮件正文总结"
            })
        }
        "themeSelect" => {
            let theme = value(id);
            doc()
                .document_element()
                .unwrap()
                .set_attribute("data-theme", &theme)?;
            if let Ok(Some(store)) = win().local_storage() {
                store.set_item("mailManager.theme", &theme)?
            }
        }
        "googleBtn" | "microsoftBtn" => {
            let p = if id == "googleBtn" {
                "google"
            } else {
                "microsoft"
            };
            if let Some(a) = win().prompt_with_message(if p == "google" {
                "请输入你的 Gmail 地址"
            } else {
                "请输入你的 Outlook 邮箱地址"
            })? {
                let r = post(&format!("oauth/{p}/start"), json!({"address":a})).await?;
                win().location().set_href(text(&r, "url"))?;
            }
        }
        "pushBtn" => {
            let key = target.get_attribute("data-key").unwrap_or_default();
            if key.is_empty() {
                return Err("服务器尚未配置推送密钥".into());
            }
            let sub = subscribe(&key).await?.as_string().unwrap_or_default();
            post(
                "push",
                serde_json::from_str(&sub).map_err(|_| JsValue::from("推送订阅失败"))?,
            )
            .await?;
            toast("推送提醒已开启")
        }
        "chatForm" => {
            post("chat",json!({"message":value("chatInput"),"model":value("chatModel"),"effort":value("chatEffort")})).await?;
            set("chatInput", "");
            dashboard::chat().await?;
            dashboard::refresh().await?;
        }
        "draftForm" => {
            let k = value("draftMailbox")
                .parse::<i64>()
                .map_err(|_| JsValue::from("请选择发件箱"))?;
            let r=post("mail/draft",json!({"mailbox_id":k,"recipient":value("draftRecipient"),"prompt":value("draftPrompt"),"model":value("chatModel"),"effort":value("chatEffort")})).await?;
            let sender = text(&r, "sender");
            DRAFT.replace(Some((k, win().crypto()?.random_uuid(), sender.into())));
            let cost = r["usage"]["total_tokens"]
                .as_i64()
                .map(|n| format!(" · 本次生成 {n} token"))
                .unwrap_or_default();
            txt("draftSender", &format!("发件人：{sender}{cost}"));
            for (i, k) in [
                ("draftTo", "recipient"),
                ("draftSubject", "subject"),
                ("draftBody", "body"),
            ] {
                set(i, text(&r, k))
            }
            hidden("draftPreview", false);
            dashboard::refresh().await?;
        }
        "draftSend" => {
            let Some((k, request, sender)) = DRAFT.with_borrow(Clone::clone) else {
                return Ok(());
            };
            let to = value("draftTo");
            if win().confirm_with_message(&format!("确认从 {sender} 发送给 {to}？"))? {
                post("mail/send",json!({"mailbox_id":k,"request_id":request,"recipient":to,"subject":value("draftSubject"),"body":value("draftBody")})).await?;
                hidden("draftPreview", true);
                DRAFT.replace(None);
                toast("邮件已发送")
            }
        }
        "copy" => {
            let title = target
                .closest("article")?
                .unwrap()
                .query_selector("h3")?
                .unwrap()
                .text_content()
                .unwrap_or_default();
            JsFuture::from(win().navigator().clipboard().write_text(&title)).await?;
            toast("已复制邮件主题")
        }
        "check" | "remove" | "read" => {
            let n = target.get_attribute("data-id").unwrap_or_default();
            match id {
                "check" => {
                    toast("正在检查邮箱…");
                    post(&format!("mailboxes/{n}/check"), V::Null).await?;
                    toast("检查完成")
                }
                "read" => {
                    post(&format!("reminders/{n}/read"), V::Null).await?;
                }
                _ => {
                    if win().confirm_with_message("移除这个邮箱及其提醒？")? {
                        api("DELETE", &format!("mailboxes/{n}"), V::Null).await?;
                    }
                }
            }
            dashboard::refresh().await?;
        }
        _ => {}
    }
    Ok(())
}
fn report(e: JsValue, id: &str) {
    let s = e
        .as_string()
        .or_else(|| Reflect::get(&e, &"message".into()).ok()?.as_string())
        .unwrap_or_else(|| "操作失败，请稍后重试".into());
    if id == "authForm" {
        txt("authError", &s)
    } else {
        toast(&s)
    }
}
fn event(e: Event) {
    let Some(mut target) = e.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
        return;
    };
    if e.type_() == "click" {
        if let Ok(Some(a)) = target.closest(".app-nav a") {
            if let Ok(Some(old)) = doc().query_selector(".nav-current") {
                let _ = old.class_list().remove_1("nav-current");
            }
            let _ = a.class_list().add_1("nav-current");
            return;
        }
        let Ok(Some(button)) = target.closest("button") else {
            return;
        };
        if button.get_attribute("type").as_deref() == Some("submit")
            || button.closest("form").ok().flatten().is_some()
        {
            return;
        }
        target = button;
    } else if e.type_() == "submit" {
        e.prevent_default()
    }
    let id = target
        .get_attribute("data-action")
        .unwrap_or_else(|| target.id());
    let busy = match id.as_str() {
        "chatForm" => Some(("chatSend", "Agent 正在回复…", "发送给 Agent")),
        "draftForm" => Some(("draftGenerate", "正在生成草稿…", "生成草稿")),
        "draftSend" => Some(("draftSend", "正在发送…", "确认发送邮件")),
        _ => None,
    };
    if let Some((btn, label, _)) = busy {
        if el(btn).has_attribute("disabled") {
            return;
        }
        disabled(btn, true);
        txt(btn, label)
    }
    spawn_local(async move {
        if let Err(err) = action(&id, target).await {
            report(err, &id)
        }
        if let Some((btn, _, label)) = busy {
            disabled(btn, false);
            txt(btn, label)
        }
    });
}
#[wasm_bindgen(start)]
pub fn start() -> Result<()> {
    let theme = doc()
        .document_element()
        .unwrap()
        .get_attribute("data-theme")
        .unwrap_or_else(|| "light".into());
    set("themeSelect", &theme);
    let listener = Closure::<dyn FnMut(Event)>::new(event);
    for name in ["click", "submit", "change"] {
        doc().add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())?
    }
    listener.forget();
    disabled("authSubmit", false);
    if let Some(status) =
        web_sys::UrlSearchParams::new_with_str(&win().location().search()?)?.get("oauth")
    {
        win()
            .history()?
            .replace_state_with_url(&JsValue::NULL, "", Some("/"))?;
        toast(if status == "success" {
            "邮箱授权成功"
        } else {
            "邮箱授权失败，请重试"
        })
    }
    spawn_local(async {
        if let Err(err) = boot().await {
            report(err, "boot")
        }
    });
    let tick = Closure::<dyn FnMut()>::new(|| {
        if ACTIVE.get() {
            spawn_local(async {
                let _ = dashboard::refresh().await;
            });
        }
    });
    win().set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        5000,
    )?;
    tick.forget();
    Ok(())
}
