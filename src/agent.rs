use super::*;
fn tool(name: &str, desc: &str, fields: &[&str]) -> V {
    let mut props = json!({});
    for f in fields {
        props[*f] = json!({"type":"string"})
    }
    if name == "recent_reminders" {
        props["limit"] = json!({"type":"integer"})
    }
    if name == "record_reminder" {
        props["priority"] = json!({"type":"string","enum":["high","normal","low"]})
    }
    json!({"type":"function","function":{"name":name,"description":desc,"parameters":{"type":"object","properties":props,"required":fields}}})
}
fn lookup(c: &Connection, id: i64, name: &str, args: &V) -> Result<V> {
    match name {
        "recent_reminders" => Ok(V::Array(rows(
            c,
            "SELECT m.address,r.sender,r.subject,r.reason,r.summary,r.priority,r.created_at FROM reminders r JOIN mailboxes m ON m.id=r.mailbox_id WHERE r.user_id=? AND r.reason<>'新验证码邮件，请及时核对' ORDER BY r.created_at DESC LIMIT ?",
            [id, args["limit"].as_i64().unwrap_or(10).clamp(1, 20)],
        )?)),
        "mailbox_status" => Ok(V::Array(rows(
            c,
            "SELECT address,interval_minutes,last_check,last_error IS NOT NULL AS has_error FROM mailboxes WHERE user_id=?",
            [id],
        )?)),
        "token_statistics" => {
            let mut v = api::usage(c, id)?;
            v.as_object_mut().unwrap().remove("items");
            Ok(v)
        }
        _ => fail(502, "工具不可用"),
    }
}
#[derive(Default)]
struct Usage {
    input: Option<i64>,
    output: Option<i64>,
    total: Option<i64>,
}
impl Usage {
    fn add(&mut self, v: &V) {
        for (dst, key) in [
            (&mut self.input, "prompt_tokens"),
            (&mut self.output, "completion_tokens"),
            (&mut self.total, "total_tokens"),
        ] {
            if let Some(n) = v[key].as_i64() {
                *dst = Some(dst.unwrap_or(0) + n)
            }
        }
    }
    fn value(&self) -> V {
        if self.total.is_none() {
            V::Null
        } else {
            json!({"input_tokens":self.input,"output_tokens":self.output,"total_tokens":self.total})
        }
    }
}
fn options(b: &V) -> Result<(&str, &str)> {
    let m = b["model"].as_str().unwrap_or("deepseek-flash");
    let e = b["effort"].as_str().unwrap_or("none");
    if !matches!(m, "deepseek-flash" | "deepseek-v4-pro")
        || !matches!(e, "none" | "low" | "high" | "max")
    {
        return fail(422, "模型参数无效");
    }
    Ok((m, e))
}
fn invoke(db: &Database, id: i64, b: &V, mode: &str, input: String) -> Result<(V, Usage)> {
    let (model, effort) = options(b)?;
    let u = one(&*db.get()?, "SELECT api_key FROM users WHERE id=?", [id])?;
    let key = account::dec(
        u["api_key"]
            .as_str()
            .context(ApiError(422, "请先设置 DeepSeek API Key"))?,
    )?;
    #[cfg(test)]
    assert!(!key.is_empty());
    let (prompt, tools) = match mode {
        "draft" => (
            include_str!("draft.txt"),
            vec![tool("record_draft", "保存草稿", &["subject", "body"])],
        ),
        "triage" => (
            include_str!("triage.txt"),
            vec![tool(
                "record_reminder",
                "记录邮件分析",
                &["uid", "priority", "reason", "summary"],
            )],
        ),
        _ => (
            include_str!("chat.txt"),
            vec![
                tool("recent_reminders", "读取最近提醒", &[]),
                tool("mailbox_status", "查询邮箱状态", &[]),
                tool("token_statistics", "读取用量", &[]),
            ],
        ),
    };
    let mut messages = vec![json!({"role":"system","content":prompt})];
    if mode == "chat" {
        messages.extend(
            rows(
                &*db.get()?,
                "SELECT role,content FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 12",
                [id],
            )?
            .into_iter()
            .rev(),
        )
    }
    messages.push(json!({"role":"user","content":input}));
    let mut usage = Usage::default();
    #[cfg(not(test))]
    let client = reqwest::blocking::Client::new();
    for _ in 0..6 {
        let payload = json!({"model":model,"reasoning_effort":effort,"thinking":{"type":if effort=="none"{"disabled"}else{"enabled"}},"max_tokens":match effort{"none"=>2048,"max"=>16384,_=>8192},"messages":messages,"tools":tools});
        #[cfg(test)]
        let data = tests::completion(&payload);
        #[cfg(not(test))]
        let data: V = client
            .post("https://api.deepseek.com/chat/completions")
            .timeout(Duration::from_secs(if mode == "triage" { 20 } else { 90 }))
            .bearer_auth(&key)
            .json(&payload)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json())
            .map_err(|_| ApiError(502, "Agent 暂时无法回复"))?;
        usage.add(&data["usage"]);
        let msg = &data["choices"][0]["message"];
        let calls = msg["tool_calls"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if mode == "chat" && calls.is_empty() && !text(msg, "content").is_empty() {
            return Ok((json!(clip(text(msg, "content"), 12000)), usage));
        }
        messages.push(msg.clone());
        for call in calls {
            let f = &call["function"];
            let args: V = serde_json::from_str(text(f, "arguments"))?;
            if mode != "chat" {
                if f["name"] == tools[0]["function"]["name"] {
                    return Ok((args, usage));
                }
                continue;
            }
            let result = lookup(&*db.get()?, id, text(f, "name"), &args)?;
            messages.push(
                json!({"role":"tool","tool_call_id":call["id"],"content":result.to_string()}),
            );
        }
        if mode != "chat" || calls.is_empty() {
            break;
        }
    }
    fail(502, "Agent 未生成有效内容")
}
pub fn chat(db: &Database, id: i64, b: &V) -> Result<V> {
    let msg = required(b, "message", 1, 4000)?;
    let (model, effort) = options(b)?;
    let (reply, u) = invoke(db, id, b, "chat", msg.into())?;
    let mut c = db.get()?;
    let tx = c.transaction()?;
    tx.execute(
        "INSERT INTO chat_messages(user_id,role,content,created_at) VALUES(?,'user',?,?)",
        params![id, msg, now()],
    )?;
    tx.execute("INSERT INTO chat_messages(user_id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,'assistant',?,?,?,?,?,?,?)",params![id,reply.as_str(),model,effort,u.input,u.output,u.total,now()])?;
    tx.commit()?;
    Ok(json!({"reply":reply,"usage":u.value()}))
}
pub fn draft(db: &Database, id: i64, b: &V, sender: &str, to: &str) -> Result<V> {
    let prompt = required(b, "prompt", 1, 4000)?;
    let (data, u) = invoke(
        db,
        id,
        b,
        "draft",
        json!({"sender":sender,"recipient":to,"prompt":prompt}).to_string(),
    )?;
    let subject = required(&data, "subject", 1, 300)?;
    let body = required(&data, "body", 1, 10000)?;
    db.get()?.execute("INSERT INTO draft_usage(user_id,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,?,?,?,?)",params![id,u.input,u.output,u.total,now()])?;
    Ok(json!({"sender":sender,"recipient":to,"subject":subject,"body":body,"usage":u.value()}))
}
pub fn enrich(db: &Database, id: i64, k: i64, addr: &str, m: V) -> Result<()> {
    let uid = text(&m, "uid");
    let (data, u) = invoke(db, id, &V::Null, "triage", m.to_string())?;
    if data["uid"] != uid {
        return Ok(());
    }
    let priority = match text(&data, "priority") {
        p @ ("low" | "high") => p,
        _ => "normal",
    };
    let summary = if m["body_preview"].is_string() {
        clip(text(&data, "summary"), 100)
    } else {
        String::new()
    };
    let c = db.get()?;
    let changed=c.execute("UPDATE reminders SET priority=?,reason=?,summary=coalesce(nullif(?,''),summary) WHERE user_id=? AND mailbox_id=? AND uid=?",params![priority,clip(text(&data,"reason"),40),summary,id,k,uid])?;
    if changed > 0 && u.total.is_some() {
        c.execute("INSERT OR IGNORE INTO token_usage(user_id,mailbox_id,uid,address,subject,input_tokens,output_tokens,total_tokens,created_at) VALUES(?,?,?,?,?,?,?,?,?)",params![id,k,uid,addr,text(&m,"subject"),u.input,u.output,u.total,now()])?;
    }
    Ok(())
}
