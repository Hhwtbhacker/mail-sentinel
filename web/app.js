"use strict";
async function api(path, method = "GET", body) {
    const r = await fetch(path, {
        method,
        credentials: "same-origin",
        headers: body ? { "Content-Type": "application/json" } : {},
        body: body ? JSON.stringify(body) : undefined,
    });
    const data = await r.json().catch(() => ({}));
    if (!r.ok)
        throw new Error(data.detail || "请求失败");
    return data;
}
function $(selector) {
    const el = document.querySelector(selector);
    if (!el)
        throw new Error("缺少页面元素 " + selector);
    return el;
}
function errorMessage(error) {
    return error instanceof Error ? error.message : String(error);
}
const THEME_KEY = "mailManager.theme";
function applyTheme(value) {
    const theme = value === "dark" ? "dark" : "light";
    document.documentElement.dataset.theme = theme;
    $('meta[name="color-scheme"]').setAttribute("content", theme);
    $('meta[name="theme-color"]').setAttribute("content", theme === "dark" ? "#101114" : "#f7f8fa");
    $("#themeSelect").value = theme;
    try {
        localStorage.setItem(THEME_KEY, theme);
    }
    catch { }
}
$("#themeSelect").value = document.documentElement.dataset.theme === "dark" ? "dark" : "light";
$("#themeSelect").onchange = () => applyTheme($("#themeSelect").value);
const navLinks = document.querySelectorAll(".app-nav a");
function syncNavigation() {
    const current = Array.from(navLinks).find(link => link.hash === location.hash) ?? navLinks[0];
    navLinks.forEach(link => {
        if (link === current)
            link.setAttribute("aria-current", "location");
        else
            link.removeAttribute("aria-current");
    });
    if (current.hash === "#compose")
        $("#compose").open = true;
}
window.addEventListener("hashchange", syncNavigation);
// Clicking the same fragment again does not fire hashchange.
$('.app-nav a[href="#compose"]').addEventListener("click", () => {
    $("#compose").open = true;
});
function filterReminders(unread) {
    $("#allFilter").setAttribute("aria-pressed", String(!unread));
    $("#unreadFilter").setAttribute("aria-pressed", String(unread));
    $("#reminders").classList.toggle("unread-only", unread);
}
$("#allFilter").onclick = () => filterReminders(false);
$("#unreadFilter").onclick = () => filterReminders(true);
function toast(message) {
    const el = $("#toast");
    el.textContent = message;
    el.classList.remove("hidden");
    setTimeout(() => el.classList.add("hidden"), 4000);
}
function text(tag, content, className) {
    const node = document.createElement(tag);
    node.textContent = content;
    if (className)
        node.className = className;
    return node;
}
function date(ts) {
    return ts
        ? new Date(ts * 1000).toLocaleString("zh-CN", {
            month: "numeric",
            day: "numeric",
            hour: "2-digit",
            minute: "2-digit",
        })
        : "尚未检查";
}
async function loadChat() {
    const history = await api("/api/chat");
    const box = $("#chatMessages");
    box.replaceChildren();
    if (!history.length)
        box.append(text("p", "还没有对话。试着问问最近有哪些重要邮件。", "chat-empty"));
    history.forEach((item) => {
        const bubble = document.createElement("div");
        bubble.className = "chat-bubble " + item.role;
        bubble.append(text("span", item.role === "user" ? "你" : "邮箱总管 Agent", "chat-author"), text("p", item.content));
        if (item.role === "assistant" && item.model)
            bubble.append(text("small", item.model));
        box.append(bubble);
    });
    box.scrollTop = box.scrollHeight;
}
async function refresh() {
    const [boxes, items] = await Promise.all([
        api("/api/mailboxes"),
        api("/api/reminders"),
    ]);
    const draftMailbox = $("#draftMailbox");
    const selected = draftMailbox.value;
    draftMailbox.replaceChildren();
    boxes
        .filter((box) => box.provider === "qq")
        .forEach((box) => {
        const option = document.createElement("option");
        option.value = String(box.id);
        option.textContent = box.address;
        draftMailbox.append(option);
    });
    if (selected)
        draftMailbox.value = selected;
    $("#mailboxCount").textContent = String(boxes.length);
    const unreadCount = items.filter((x) => !x.read_at).length;
    $("#reminders").classList.toggle("no-unread", unreadCount === 0);
    $("#unreadCount").textContent = String(unreadCount);
    $("#markAllRead").disabled = unreadCount === 0;
    $("#reminderBadge").textContent = items.length + " 条";
    const checks = boxes.map((x) => x.last_check).filter((ts) => !!ts);
    $("#lastCheck").textContent = checks.length
        ? Math.max(0, Math.floor(Date.now() / 1000 - Math.max(...checks))) + " 秒前"
        : "—";
    const boxList = $("#mailboxList");
    boxList.replaceChildren();
    if (!boxes.length)
        boxList.append(text("p", "还没有连接邮箱。添加后会自动开始检查。", "empty-small"));
    boxes.forEach((box) => {
        const row = document.createElement("div");
        row.className = "mailbox";
        const icon = text("span", { qq: "Q", google: "G", microsoft: "O" }[box.provider], "mailbox-icon " + box.provider);
        const details = document.createElement("div");
        details.className = "mailbox-details";
        details.append(text("strong", box.address), text("small", box.last_error ? "检查失败：" + box.last_error : "约每 5 秒检查 · " + date(box.last_check)));
        const actions = document.createElement("div");
        actions.className = "mailbox-actions";
        const check = text("button", "检查", "mini-button");
        check.onclick = async () => {
            check.disabled = true;
            toast("正在检查邮箱…");
            try {
                await api(`/api/mailboxes/${box.id}/check`, "POST");
                await refresh();
                toast("检查完成");
            }
            catch (e) {
                toast(errorMessage(e));
            }
            finally {
                check.disabled = false;
            }
        };
        const remove = text("button", "移除", "mini-button danger");
        remove.onclick = async () => {
            if (!confirm("移除这个邮箱及其提醒？"))
                return;
            try {
                await api(`/api/mailboxes/${box.id}`, "DELETE");
                await refresh();
            }
            catch (e) {
                toast(errorMessage(e));
            }
        };
        actions.append(check, remove);
        row.append(icon, details, actions);
        boxList.append(row);
    });
    const list = $("#reminderList");
    list.replaceChildren();
    if (!items.length) {
        const empty = document.createElement("div");
        empty.className = "empty-state";
        empty.append(text("h3", "暂无收件提醒"), text("p", "连接邮箱后，新邮件提醒会显示在这里。"));
        list.append(empty);
    }
    items.forEach((item) => {
        const card = document.createElement("article");
        card.className = "reminder" + (item.read_at ? " read" : "");
        const meta = document.createElement("div");
        meta.className = "reminder-meta";
        meta.append(text("span", item.address, "address"), text("span", date(item.created_at)));
        const title = text("h3", item.subject);
        const sender = text("p", item.sender, "sender");
        const summary = document.createElement("div");
        summary.className = "ai-summary";
        summary.append(text("span", "邮件摘要", "summary-label"), text("p", item.summary || "这封邮件暂无正文总结。开启智能总结后，新邮件会显示简要内容。", item.summary ? "" : "summary-empty"));
        const reason = text("p", "提醒原因 · " + item.reason, "reason");
        const bottom = document.createElement("div");
        bottom.className = "reminder-bottom";
        const actions = document.createElement("div");
        actions.className = "reminder-actions";
        const open = document.createElement("a");
        open.className = "open-mail";
        open.href = item.mail_url;
        open.target = "_blank";
        open.rel = "noopener noreferrer";
        open.textContent = "打开邮箱查找 ↗";
        open.title = "IMAP 无法提供单封邮件的网页直达地址，请按主题查找";
        const copy = text("button", "复制主题", "link-button");
        copy.onclick = async () => {
            try {
                await navigator.clipboard.writeText(item.subject);
                toast("已复制邮件主题");
            }
            catch {
                toast("复制失败，请手动选择主题");
            }
        };
        actions.append(open, copy);
        if (item.read_at) {
            actions.append(text("span", "已阅", "read-status"));
        }
        else {
            const done = text("button", "标为已阅", "link-button");
            done.onclick = async () => {
                try {
                    await api(`/api/reminders/${item.id}/read`, "POST");
                    await refresh();
                }
                catch (e) {
                    toast(errorMessage(e));
                }
            };
            actions.append(done);
        }
        bottom.append(text("span", item.priority === "high" ? "优先查看" : "阅览提醒", "priority " + item.priority), actions);
        card.append(meta, title, sender, summary, reason);
        card.append(bottom);
        list.append(card);
    });
}
let pendingDraft = null;
$("#chatForm").onsubmit = async (event) => {
    event.preventDefault();
    const message = $("#chatInput").value.trim();
    if (!message)
        return;
    const send = $("#chatSend");
    send.disabled = true;
    send.textContent = "Agent 正在回复…";
    try {
        await api("/api/chat", "POST", {
            message,
            model: $("#chatModel").value,
            effort: $("#chatEffort").value,
        });
        $("#chatInput").value = "";
        await Promise.all([loadChat(), refresh()]);
    }
    catch (e) {
        toast(errorMessage(e));
    }
    finally {
        send.disabled = false;
        send.textContent = "发送给 Agent";
    }
};
$("#draftForm").onsubmit = async (event) => {
    event.preventDefault();
    const button = $("#draftGenerate");
    button.disabled = true;
    button.textContent = "正在生成草稿…";
    try {
        const mailboxId = Number($("#draftMailbox").value);
        const draft = await api("/api/mail/draft", "POST", {
            mailbox_id: mailboxId,
            recipient: $("#draftRecipient").value.trim(),
            prompt: $("#draftPrompt").value.trim(),
            model: $("#chatModel").value,
            effort: $("#chatEffort").value,
        });
        pendingDraft = { mailboxId, requestId: crypto.randomUUID() };
        $("#draftSender").textContent = "发件人：" + draft.sender;
        $("#draftTo").value = draft.recipient;
        $("#draftSubject").value = draft.subject;
        $("#draftBody").value = draft.body;
        $("#draftPreview").classList.remove("hidden");
        await refresh();
    }
    catch (e) {
        toast(errorMessage(e));
    }
    finally {
        button.disabled = false;
        button.textContent = "生成草稿";
    }
};
$("#draftSend").onclick = async () => {
    if (!pendingDraft)
        return;
    const { mailboxId, requestId } = pendingDraft;
    const recipient = $("#draftTo").value.trim(), subject = $("#draftSubject").value.trim(), body = $("#draftBody").value.trim();
    if (!recipient || !subject || !body) {
        toast("请填写收件人、主题和正文");
        return;
    }
    if (!confirm("确认从 " +
        ($("#draftSender").textContent ?? "").split(" · ")[0].replace("发件人：", "") +
        " 发送给 " +
        recipient +
        "？"))
        return;
    const button = $("#draftSend");
    button.disabled = true;
    button.textContent = "正在发送…";
    try {
        await api("/api/mail/send", "POST", {
            mailbox_id: mailboxId,
            recipient,
            subject,
            body,
            request_id: requestId,
        });
        $("#draftPreview").classList.add("hidden");
        pendingDraft = null;
        toast("邮件已发送");
    }
    catch (e) {
        toast(errorMessage(e) + "。若需重试，请重新生成草稿。");
    }
    finally {
        button.disabled = false;
        button.textContent = "确认发送邮件";
    }
};
let me = null;
let registering = false;
async function boot() {
    try {
        me = await api("/api/me");
    }
    catch {
        me = null;
    }
    $("#authView").classList.toggle("hidden", !!me);
    $("#dashboard").classList.toggle("hidden", !me);
    $("#logoutBtn").classList.toggle("hidden", !me);
    $("#accountName").textContent = me?.email || "";
    if (me) {
        $("#keyStatus").textContent = me.has_api_key ? "已配置" : "未配置";
        $("#summaryToggle").checked = me.body_summary_enabled;
        $("#googleBtn").disabled = !me.oauth_google;
        $("#microsoftBtn").disabled = !me.oauth_microsoft;
        await refresh();
        await loadChat();
        syncNavigation();
        if (location.hash)
            document.getElementById(location.hash.slice(1))?.scrollIntoView();
    }
}
function showPassword(visible) {
    $("#authPassword").type = visible ? "text" : "password";
    $("#showPassword").textContent = visible ? "隐藏" : "显示";
    $("#showPassword").setAttribute("aria-pressed", String(visible));
}
$("#showPassword").onclick = () => showPassword($("#authPassword").type === "password");
function setAuthMode(create) {
    registering = create;
    $("#forgotRow").classList.toggle("hidden", registering);
    showPassword(false);
    $("#authPassword").autocomplete = registering ? "new-password" : "current-password";
    $("#authTitle").textContent = registering ? "创建你的账号" : "欢迎回来";
    $("#authHint").textContent = registering ? "一个地方管理所有邮箱提醒" : "登录后查看你的收件提醒";
    $("#authSubmit").textContent = registering ? "创建账号" : "登录";
    $("#authSwitchLead").textContent = registering ? "已有账号？" : "还没有账号？";
    $("#authSwitch").textContent = registering ? "返回登录" : "创建账号";
    $("#authError").textContent = "";
}
$("#authSwitch").onclick = () => setAuthMode(!registering);
function recoveryView(active) {
    const login = $("#authForm");
    const email = login.querySelector("[name=email]");
    const address = active ? email.value : $("#resetEmail").value;
    showPassword(false);
    login.reset();
    $("#resetForm").reset();
    (active ? $("#resetEmail") : email).value = address;
    for (const id of ["#authForm", "#forgotRow", "#switchRow"]) {
        $(id).classList.toggle("hidden", active);
    }
    $("#resetForm").classList.toggle("hidden", !active);
    $("#authTitle").textContent = active ? "重置密码" : "欢迎回来";
    $("#authHint").textContent = active ? "重置后所有设备都需要重新登录" : "登录后查看你的收件提醒";
    $("#authError").textContent = "";
    $("#resetStatus").textContent = "";
    if (active)
        $("#resetEmail").focus();
}
$("#forgotBtn").onclick = () => recoveryView(true);
$("#backLogin").onclick = () => recoveryView(false);
$("#requestCode").onclick = async () => {
    const email = $("#resetEmail");
    if (!email.reportValidity())
        return;
    $("#authError").textContent = "";
    $("#resetStatus").textContent = "";
    $("#requestCode").disabled = true;
    try {
        await api("/api/password/forgot", "POST", { email: email.value });
        $("#resetStatus").textContent = "如该邮箱已注册，请到原邮箱查看。重置码 10 分钟有效，期间不会重复发送。";
        $("#resetCode").focus();
    }
    catch (e) {
        $("#authError").textContent = errorMessage(e);
    }
    finally {
        $("#requestCode").disabled = false;
    }
};
$("#resetForm").onsubmit = async (event) => {
    event.preventDefault();
    const password = $("#newPassword").value;
    if (password !== $("#repeatPassword").value) {
        $("#authError").textContent = "两次密码输入不一致";
        return;
    }
    $("#resetSubmit").disabled = true;
    try {
        await api("/api/password/reset", "POST", {
            email: $("#resetEmail").value, code: $("#resetCode").value.trim(), password,
        });
        recoveryView(false);
        $("#authHint").textContent = "密码已重置，请用新密码登录并重新开启推送";
    }
    catch (e) {
        $("#authError").textContent = errorMessage(e);
    }
    finally {
        $("#resetSubmit").disabled = false;
    }
};
$("#authForm").onsubmit = async (event) => {
    event.preventDefault();
    $("#authError").textContent = "";
    const form = $("#authForm");
    const f = new FormData(form);
    try {
        $("#authSubmit").disabled = $("#authSwitch").disabled = true;
        $("#authSubmit").textContent = registering ? "正在创建…" : "正在登录…";
        await api(registering ? "/api/register" : "/api/login", "POST", {
            email: String(f.get("email") ?? ""),
            password: String(f.get("password") ?? ""),
        });
        form.reset();
        setAuthMode(false);
        await boot();
    }
    catch (e) {
        $("#authError").textContent = errorMessage(e);
    }
    finally {
        $("#authSubmit").disabled = $("#authSwitch").disabled = false;
        $("#authSubmit").textContent = registering ? "创建账号" : "登录";
    }
};
$("#logoutBtn").onclick = async () => {
    await api("/api/logout", "POST");
    me = null;
    await boot();
};
$("#refreshBtn").onclick = () => refresh().catch((e) => toast(errorMessage(e)));
$("#markAllRead").onclick = async () => {
    const button = $("#markAllRead");
    button.disabled = true;
    try {
        const result = await api("/api/reminders/read-all", "POST");
        await refresh();
        toast(result.updated ? `已将 ${result.updated} 条提醒标为已阅` : "没有未阅提醒");
    }
    catch (e) {
        toast(errorMessage(e));
        button.disabled = false;
    }
};
$("#mailboxForm").onsubmit = async (event) => {
    event.preventDefault();
    const form = $("#mailboxForm");
    const f = new FormData(form);
    try {
        await api("/api/mailboxes", "POST", {
            provider: "qq",
            address: String(f.get("address") ?? ""),
            secret: String(f.get("secret") ?? ""),
            interval_minutes: 5,
        });
        form.reset();
        const details = form.closest("details");
        if (details)
            details.open = false;
        await refresh();
        toast("已添加邮箱");
    }
    catch (e) {
        toast(errorMessage(e));
    }
};
$("#keyForm").onsubmit = async (event) => {
    event.preventDefault();
    try {
        await api("/api/settings/api-key", "PUT", { api_key: $("#apiKey").value });
        $("#apiKey").value = "";
        if (me)
            me.has_api_key = true;
        $("#keyStatus").textContent = "已配置";
        toast("密钥已保存");
    }
    catch (e) {
        toast(errorMessage(e));
    }
};
$("#summaryToggle").onchange = async (event) => {
    const enabled = $("#summaryToggle").checked;
    try {
        await api("/api/settings/body-summary", "PUT", { enabled });
        if (me)
            me.body_summary_enabled = enabled;
        toast(enabled ? "已开启：新邮件将生成智能总结" : "已关闭邮件正文总结");
    }
    catch (e) {
        $("#summaryToggle").checked = !enabled;
        toast(errorMessage(e));
    }
};
async function oauth(provider) {
    const address = prompt(provider === "google" ? "请输入你的 Gmail 地址" : "请输入你的 Outlook 邮箱地址");
    if (!address)
        return;
    try {
        const result = await api(`/api/oauth/${provider}/start`, "POST", { address });
        location.href = result.url;
    }
    catch (e) {
        toast(errorMessage(e));
    }
}
$("#googleBtn").onclick = () => oauth("google");
$("#microsoftBtn").onclick = () => oauth("microsoft");
$("#pushBtn").onclick = async () => {
    try {
        if (!me?.push_public_key)
            throw Error("服务器尚未配置推送密钥");
        if (!("serviceWorker" in navigator) || !("PushManager" in window))
            throw Error("此浏览器不支持网页推送");
        const registration = await navigator.serviceWorker.register("/assets/sw.js");
        const permission = await Notification.requestPermission();
        if (permission !== "granted")
            throw Error("未获得通知权限");
        const raw = atob((me.push_public_key + "=".repeat((4 - (me.push_public_key.length % 4)) % 4))
            .replace(/-/g, "+")
            .replace(/_/g, "/"));
        const key = Uint8Array.from(raw, (c) => c.charCodeAt(0));
        const subscription = await registration.pushManager.subscribe({
            userVisibleOnly: true,
            applicationServerKey: key,
        });
        await api("/api/push", "POST", subscription.toJSON());
        toast("推送提醒已开启");
    }
    catch (e) {
        toast(errorMessage(e));
    }
};
const oauthResult = new URLSearchParams(location.search).get("oauth");
if (oauthResult) {
    history.replaceState({}, "", "/");
    setTimeout(() => toast(oauthResult === "success" ? "邮箱授权成功" : "邮箱授权失败，请重试"), 300);
}
boot().catch((e) => toast(errorMessage(e)));
setInterval(() => {
    if (me)
        refresh().catch(() => { });
}, 5000);
