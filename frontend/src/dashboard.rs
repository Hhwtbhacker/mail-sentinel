use super::*;
use std::fmt::Write;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn field(v: &V, k: &str) -> String {
    escape(text(v, k))
}
fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn date(t: &V) -> String {
    match t.as_f64() {
        Some(n) => Date::new(&(n * 1000.).into())
            .to_locale_string("zh-CN", &JsValue::UNDEFINED)
            .into(),
        None => "尚未检查".into(),
    }
}
fn count(v: &V) -> String {
    let n = v.as_f64().unwrap_or_default();
    js_sys::Number::from(n).to_locale_string("zh-CN").into()
}
fn tokens(item: &V) -> String {
    if item["total_tokens"].is_null() {
        return "用量未返回".into();
    }
    format!(
        "{} token（输入 {} / 输出 {}）",
        count(&item["total_tokens"]),
        count(&item["input_tokens"]),
        count(&item["output_tokens"])
    )
}
pub async fn chat() -> Result<()> {
    let r = get("chat").await?;
    let mut html = String::new();
    for m in list(&r) {
        let (class, label) = if m["role"] == "assistant" {
            ("assistant", "邮箱总管 Agent")
        } else {
            ("user", "你")
        };
        write!(
            html,
            r#"<div class="chat-bubble {class}"><span class="chat-author">{label}</span><p>{}</p>"#,
            field(m, "content")
        )
        .unwrap();
        if !m["total_tokens"].is_null() {
            write!(
                html,
                "<small>{} · {} token</small>",
                field(m, "model"),
                count(&m["total_tokens"])
            )
            .unwrap()
        }
        html.push_str("</div>");
    }
    if html.is_empty() {
        html.push_str(r#"<p class="chat-empty">还没有对话。试着问问最近有哪些重要邮件。</p>"#)
    }
    let node = el("chatMessages");
    node.set_inner_html(&html);
    node.set_scroll_top(node.scroll_height());
    Ok(())
}
fn boxes(items: &[V]) {
    txt("mailboxCount", &items.len().to_string());
    let last = items.iter().filter_map(|m| m["last_check"].as_i64()).max();
    txt(
        "lastCheck",
        &last
            .map(|s| format!("{} 秒前", (Date::now() as i64 / 1000 - s).max(0)))
            .unwrap_or_else(|| "—".into()),
    );
    let mut html = String::new();
    let mut choices = String::new();
    let selected = value("draftMailbox");
    for b in items {
        let id = b["id"].as_i64().unwrap_or_default();
        let address = field(b, "address");
        let (p, icon) = match text(b, "provider") {
            "google" => ("google", "G"),
            "microsoft" => ("microsoft", "O"),
            _ => {
                write!(choices, r#"<option value="{id}">{address}</option>"#).unwrap();
                ("qq", "Q")
            }
        };
        let status = if b["last_error"].is_null() {
            format!("约每 5 秒检查 · {}", date(&b["last_check"]))
        } else {
            format!("检查失败：{}", field(b, "last_error"))
        };
        write!(html,r#"<div class="mailbox"><span class="mailbox-icon {p}">{icon}</span><div class="mailbox-details"><strong>{address}</strong><small>{status}</small></div><div class="mailbox-actions"><button data-action="check" data-id="{id}" class="mini-button">检查</button><button data-action="remove" data-id="{id}" class="mini-button danger">移除</button></div></div>"#).unwrap();
    }
    if html.is_empty() {
        html.push_str(r#"<p class="empty-small">还没有连接邮箱。添加后会自动开始检查。</p>"#)
    }
    el("mailboxList").set_inner_html(&html);
    el("draftMailbox").set_inner_html(&choices);
    if selected
        .parse::<i64>()
        .is_ok_and(|id| items.iter().any(|m| m["id"] == id))
    {
        set("draftMailbox", &selected)
    }
}
fn reminders(items: &[V]) {
    let unread = items.iter().filter(|r| r["read_at"].is_null()).count();
    txt("unreadCount", &unread.to_string());
    txt("reminderBadge", &format!("{} 条", items.len()));
    disabled("markAllRead", unread == 0);
    let mut html = String::new();
    for r in items {
        let read = !r["read_at"].is_null();
        let class = if read { " read" } else { "" };
        let id = r["id"].as_i64().unwrap_or_default();
        let priority = field(r, "priority");
        let label = if priority == "high" {
            "优先查看"
        } else {
            "阅览提醒"
        };
        let subject = field(r, "subject");
        let addr = field(r, "address");
        let sender = field(r, "sender");
        let reason = field(r, "reason");
        let url = if text(r, "mail_url").starts_with("https://") {
            field(r, "mail_url")
        } else {
            "#".into()
        };
        let mut summary = field(r, "summary");
        if summary.is_empty() {
            summary = "这封邮件暂无正文总结。开启智能总结后，新邮件会显示简要内容。".into()
        }
        write!(html,r#"<article class="reminder{class}"><div class="reminder-meta"><span class="address">{addr}</span><span>{}</span></div><h3>{subject}</h3><p class="sender">{sender}</p><div class="ai-summary"><span class="summary-label">✦ AGENT 总结</span><p>{summary}</p></div><p class="reason">提醒原因 · {reason}</p>"#,date(&r["created_at"])).unwrap();
        if !r["total_tokens"].is_null() {
            write!(
                html,
                r#"<p class="token-line">本封 Agent 用量 · {}</p>"#,
                tokens(r)
            )
            .unwrap()
        }
        write!(html,r#"<div class="reminder-bottom"><span class="priority {priority}">{label}</span><div class="reminder-actions"><a href="{url}" target="_blank" rel="noopener noreferrer" class="open-mail">打开邮箱查找 ↗</a><button class="link-button" data-action="copy">复制主题</button>"#).unwrap();
        if !read {
            write!(
                html,
                r#"<button class="link-button" data-action="read" data-id="{id}">标为已阅</button>"#
            )
            .unwrap()
        }
        html.push_str("</div></div></article>");
    }
    if html.is_empty() {
        html.push_str(r#"<div class="empty-state"><div class="empty-icon">✉</div><h3>这里暂时很安静</h3><p>连接邮箱后，值得留意的新邮件会出现在这里。</p></div>"#)
    }
    el("reminderList").set_inner_html(&html)
}
pub async fn refresh() -> Result<()> {
    let b = get("mailboxes").await?;
    let r = get("reminders").await?;
    let usage = get("usage").await?;
    boxes(list(&b));
    reminders(list(&r));
    txt("totalTokens", &count(&usage["total_tokens"]));
    txt("todayTokens", &count(&usage["today_tokens"]));
    let mut html = String::new();
    for m in list(&usage["items"]) {
        write!(html,r#"<div class="usage-item"><div class="usage-item-heading"><strong>{}</strong><b>{}</b></div><small>{} · {}</small></div>"#,field(m,"subject"),tokens(m),field(m,"address"),date(&m["created_at"])).unwrap();
    }
    if html.is_empty() {
        html.push_str(r#"<p class="empty-small">暂无可统计的 Agent 调用。</p>"#)
    }
    el("usageList").set_inner_html(&html);
    Ok(())
}
