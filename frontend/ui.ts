interface Controls {
  "#logoutBtn": HTMLButtonElement;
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
  $("#themeSelect").value = theme;
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch {}
}
try {
  applyTheme(localStorage.getItem(THEME_KEY) ?? "light");
} catch {
  applyTheme("light");
}
$("#themeSelect").onchange = () => applyTheme($("#themeSelect").value);
document.querySelectorAll(".app-nav a").forEach((link) => {
  link.addEventListener("click", () => {
    document.querySelectorAll(".app-nav a").forEach((other) => other.classList.remove("nav-current"));
    link.classList.add("nav-current");
  });
});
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
