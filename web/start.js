import init from "./ui.js";
window.subscribePush = async key => {
  if (!("serviceWorker" in navigator && "PushManager" in window)) throw Error("浏览器不支持推送");
  if (await Notification.requestPermission() !== "granted") throw Error("未获得通知权限");
  const worker = await navigator.serviceWorker.register("/assets/sw.js");
  const sub = await worker.pushManager.subscribe({userVisibleOnly:true, applicationServerKey:key});
  return JSON.stringify(sub);
};
init().catch(() => {
  document.querySelector("#authError").textContent = "网页加载失败，请刷新重试或检查浏览器 WebAssembly 支持。";
});
