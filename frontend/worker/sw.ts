const worker = globalThis as unknown as ServiceWorkerGlobalScope;
worker.addEventListener("push", (event) => {
  let data: { title?: string; body?: string } = {};
  try {
    data = event.data?.json() ?? {};
  } catch {}
  event.waitUntil(
    worker.registration.showNotification(data.title || "邮箱总管提醒", {
      body: data.body || "有值得查看的新邮件",
      icon: "/assets/icon.svg",
      badge: "/assets/icon.svg",
      data: { url: "/" },
    }),
  );
});
worker.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(worker.clients.openWindow(event.notification.data?.url || "/"));
});
