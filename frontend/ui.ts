interface Controls {
  "#logoutBtn": HTMLButtonElement;
  "#authPassword": HTMLInputElement;
  "#showPassword": HTMLButtonElement;
  "#compose": HTMLDetailsElement;
  "#resetEmail": HTMLInputElement;
  "#resetCode": HTMLInputElement;
  "#newPassword": HTMLInputElement;
  "#repeatPassword": HTMLInputElement;
  "#resetForm": HTMLFormElement;
  "#requestCode": HTMLButtonElement;
  "#resetSubmit": HTMLButtonElement;
  "#authForm": HTMLFormElement;
  "#authSubmit": HTMLButtonElement;
  "#authSwitch": HTMLButtonElement;
  "#refreshBtn": HTMLButtonElement;
  "#chatForm": HTMLFormElement;
  "#chatModel": HTMLSelectElement;
  "#chatEffort": HTMLSelectElement;
  "#chatInput": HTMLTextAreaElement;
  "#chatSend": HTMLButtonElement;
  "#draftForm": HTMLFormElement;
  "#draftMailbox": HTMLSelectElement;
  "#draftRecipient": HTMLInputElement;
  "#draftPrompt": HTMLTextAreaElement;
  "#draftGenerate": HTMLButtonElement;
  "#draftTo": HTMLInputElement;
  "#draftSubject": HTMLInputElement;
  "#draftBody": HTMLTextAreaElement;
  "#draftSend": HTMLButtonElement;
  "#markAllRead": HTMLButtonElement;
  "#mailboxForm": HTMLFormElement;
  "#googleBtn": HTMLButtonElement;
  "#microsoftBtn": HTMLButtonElement;
  "#themeSelect": HTMLSelectElement;
  "#keyForm": HTMLFormElement;
  "#apiKey": HTMLInputElement;
  "#summaryToggle": HTMLInputElement;
  "#pushBtn": HTMLButtonElement;
}
function $<K extends keyof Controls>(selector: K): Controls[K];
function $(selector: string): HTMLElement;
function $(selector: string) {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error("缺少页面元素 " + selector);
  return el;
}
function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
const THEME_KEY = "mailManager.theme";
function applyTheme(value: string) {
  const theme = value === "dark" ? "dark" : "light";
  document.documentElement.dataset.theme = theme;
  $('meta[name="color-scheme"]').setAttribute("content", theme);
  $('meta[name="theme-color"]').setAttribute("content", theme === "dark" ? "#101114" : "#f7f8fa");
  $("#themeSelect").value = theme;
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch {}
}
$("#themeSelect").value = document.documentElement.dataset.theme === "dark" ? "dark" : "light";
$("#themeSelect").onchange = () => applyTheme($("#themeSelect").value);
const navLinks = document.querySelectorAll<HTMLAnchorElement>(".app-nav a");
function syncNavigation() {
  const current = Array.from(navLinks).find(link => link.hash === location.hash) ?? navLinks[0];
  navLinks.forEach(link => {
    if (link === current) link.setAttribute("aria-current", "location");
    else link.removeAttribute("aria-current");
  });
  if (current.hash === "#compose") $("#compose").open = true;
}
window.addEventListener("hashchange", syncNavigation);
// Clicking the same fragment again does not fire hashchange.
$('.app-nav a[href="#compose"]').addEventListener("click", () => {
  $("#compose").open = true;
});
function filterReminders(unread: boolean) {
  $("#allFilter").setAttribute("aria-pressed", String(!unread));
  $("#unreadFilter").setAttribute("aria-pressed", String(unread));
  $("#reminders").classList.toggle("unread-only", unread);
}
$("#allFilter").onclick = () => filterReminders(false);
$("#unreadFilter").onclick = () => filterReminders(true);
function toast(message: string) {
  const el = $("#toast");
  el.textContent = message;
  el.classList.remove("hidden");
  setTimeout(() => el.classList.add("hidden"), 4000);
}
function text<K extends keyof HTMLElementTagNameMap>(tag: K, content: string, className?: string) {
  const node = document.createElement(tag);
  node.textContent = content;
  if (className) node.className = className;
  return node;
}
function date(ts: number | null) {
  return ts
    ? new Date(ts * 1000).toLocaleString("zh-CN", {
        month: "numeric",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      })
    : "尚未检查";
}
