async function loadChat() {
  const history = await api("/api/chat");
  const box = $("#chatMessages");
  box.replaceChildren();
  if (!history.length) box.append(text("p", "还没有对话。试着问问最近有哪些重要邮件。", "chat-empty"));
  history.forEach((item) => {
    const bubble = document.createElement("div");
    bubble.className = "chat-bubble " + item.role;
    bubble.append(
      text("span", item.role === "user" ? "你" : "邮箱总管 Agent", "chat-author"),
      text("p", item.content),
    );
    if (item.role === "assistant" && item.model) bubble.append(text("small", item.model));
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
  if (selected) draftMailbox.value = selected;
  $("#mailboxCount").textContent = String(boxes.length);
  const unreadCount = items.filter((x) => !x.read_at).length;
  $("#reminders").classList.toggle("no-unread", unreadCount === 0);
  $("#unreadCount").textContent = String(unreadCount);
  $("#markAllRead").disabled = unreadCount === 0;
  $("#reminderBadge").textContent = items.length + " 条";
  const checks = boxes.map((x) => x.last_check).filter((ts): ts is number => !!ts);
  $("#lastCheck").textContent = checks.length
    ? Math.max(0, Math.floor(Date.now() / 1000 - Math.max(...checks))) + " 秒前"
    : "—";
  const boxList = $("#mailboxList");
  boxList.replaceChildren();
  if (!boxes.length) boxList.append(text("p", "还没有连接邮箱。添加后会自动开始检查。", "empty-small"));
  boxes.forEach((box) => {
    const row = document.createElement("div");
    row.className = "mailbox";
    const icon = text(
      "span",
      { qq: "Q", google: "G", microsoft: "O" }[box.provider],
      "mailbox-icon " + box.provider,
    );
    const details = document.createElement("div");
    details.className = "mailbox-details";
    details.append(
      text("strong", box.address),
      text(
        "small",
        box.last_error ? "检查失败：" + box.last_error : "约每 5 秒检查 · " + date(box.last_check),
      ),
    );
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
      } catch (e) {
        toast(errorMessage(e));
      } finally {
        check.disabled = false;
      }
    };
    const remove = text("button", "移除", "mini-button danger");
    remove.onclick = async () => {
      if (!confirm("移除这个邮箱及其提醒？")) return;
      try {
        await api(`/api/mailboxes/${box.id}`, "DELETE");
        await refresh();
      } catch (e) {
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
    empty.append(
      text("h3", "暂无收件提醒"),
      text("p", "连接邮箱后，新邮件提醒会显示在这里。"),
    );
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
    summary.append(
      text("span", "邮件摘要", "summary-label"),
      text(
        "p",
        item.summary || "这封邮件暂无正文总结。开启智能总结后，新邮件会显示简要内容。",
        item.summary ? "" : "summary-empty",
      ),
    );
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
      } catch {
        toast("复制失败，请手动选择主题");
      }
    };
    actions.append(open, copy);
    if (item.read_at) {
      actions.append(text("span", "已阅", "read-status"));
    } else {
      const done = text("button", "标为已阅", "link-button");
      done.onclick = async () => {
        try {
          await api(`/api/reminders/${item.id}/read`, "POST");
          await refresh();
        } catch (e) {
          toast(errorMessage(e));
        }
      };
      actions.append(done);
    }
    bottom.append(
      text("span", item.priority === "high" ? "优先查看" : "阅览提醒", "priority " + item.priority),
      actions,
    );
    card.append(meta, title, sender, summary, reason);
    card.append(bottom);
    list.append(card);
  });
}
