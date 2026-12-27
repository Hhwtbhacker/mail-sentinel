let me: Account | null = null;
let registering = false;
async function boot() {
  try {
    me = await api("/api/me");
  } catch {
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
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
  }
}
function showPassword(visible: boolean) {
  $("#authPassword").type = visible ? "text" : "password";
  $("#showPassword").textContent = visible ? "隐藏" : "显示";
  $("#showPassword").setAttribute("aria-pressed", String(visible));
}
$("#showPassword").onclick = () => showPassword($("#authPassword").type === "password");
function setAuthMode(create: boolean) {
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
function recoveryView(active: boolean) {
  const login = $("#authForm");
  const email = login.querySelector<HTMLInputElement>("[name=email]")!;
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
  if (active) $("#resetEmail").focus();
}
$("#forgotBtn").onclick = () => recoveryView(true);
$("#backLogin").onclick = () => recoveryView(false);
$("#requestCode").onclick = async () => {
  const email = $("#resetEmail");
  if (!email.reportValidity()) return;
  $("#authError").textContent = "";
  $("#resetStatus").textContent = "";
  $("#requestCode").disabled = true;
  try {
    await api("/api/password/forgot", "POST", { email: email.value });
    $("#resetStatus").textContent = "如该邮箱已注册，请到原邮箱查看。重置码 10 分钟有效，期间不会重复发送。";
    $("#resetCode").focus();
  } catch (e) {
    $("#authError").textContent = errorMessage(e);
  } finally {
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
  } catch (e) {
    $("#authError").textContent = errorMessage(e);
  } finally {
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
  } catch (e) {
    $("#authError").textContent = errorMessage(e);
  } finally {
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
  } catch (e) {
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
    if (details) details.open = false;
    await refresh();
    toast("已添加邮箱");
  } catch (e) {
    toast(errorMessage(e));
  }
};
$("#keyForm").onsubmit = async (event) => {
  event.preventDefault();
  try {
    await api("/api/settings/api-key", "PUT", { api_key: $("#apiKey").value });
    $("#apiKey").value = "";
    if (me) me.has_api_key = true;
    $("#keyStatus").textContent = "已配置";
    toast("密钥已保存");
  } catch (e) {
    toast(errorMessage(e));
  }
};
$("#summaryToggle").onchange = async (event) => {
  const enabled = $("#summaryToggle").checked;
  try {
    await api("/api/settings/body-summary", "PUT", { enabled });
    if (me) me.body_summary_enabled = enabled;
    toast(enabled ? "已开启：新邮件将生成智能总结" : "已关闭邮件正文总结");
  } catch (e) {
    $("#summaryToggle").checked = !enabled;
    toast(errorMessage(e));
  }
};
async function oauth(provider: "google" | "microsoft") {
  const address = prompt(
    provider === "google" ? "请输入你的 Gmail 地址" : "请输入你的 Outlook 邮箱地址",
  );
  if (!address) return;
  try {
    const result = await api(`/api/oauth/${provider}/start`, "POST", { address });
    location.href = result.url;
  } catch (e) {
    toast(errorMessage(e));
  }
}
$("#googleBtn").onclick = () => oauth("google");
$("#microsoftBtn").onclick = () => oauth("microsoft");
$("#pushBtn").onclick = async () => {
  try {
    if (!me?.push_public_key) throw Error("服务器尚未配置推送密钥");
    if (!("serviceWorker" in navigator) || !("PushManager" in window))
      throw Error("此浏览器不支持网页推送");
    const registration = await navigator.serviceWorker.register("/assets/sw.js");
    const permission = await Notification.requestPermission();
    if (permission !== "granted") throw Error("未获得通知权限");
    const raw = atob(
      (me.push_public_key + "=".repeat((4 - (me.push_public_key.length % 4)) % 4))
        .replace(/-/g, "+")
        .replace(/_/g, "/"),
    );
    const key = Uint8Array.from(raw, (c) => c.charCodeAt(0));
    const subscription = await registration.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: key,
    });
    await api("/api/push", "POST", subscription.toJSON());
    toast("推送提醒已开启");
  } catch (e) {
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
  if (me) refresh().catch(() => {});
}, 5000);
