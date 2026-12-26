let pendingDraft: { mailboxId: number; requestId: string } | null = null;
$("#chatForm").onsubmit = async (event) => {
  event.preventDefault();
  const message = $("#chatInput").value.trim();
  if (!message) return;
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
  } catch (e) {
    toast(errorMessage(e));
  } finally {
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
    $("#draftSender").textContent =
      "发件人：" +
      draft.sender +
      (draft.usage ? " · 本次生成 " + draft.usage.total_tokens + " token" : "");
    $("#draftTo").value = draft.recipient;
    $("#draftSubject").value = draft.subject;
    $("#draftBody").value = draft.body;
    $("#draftPreview").classList.remove("hidden");
    await refresh();
  } catch (e) {
    toast(errorMessage(e));
  } finally {
    button.disabled = false;
    button.textContent = "生成草稿";
  }
};
$("#draftSend").onclick = async () => {
  if (!pendingDraft) return;
  const { mailboxId, requestId } = pendingDraft;
  const recipient = $("#draftTo").value.trim(),
    subject = $("#draftSubject").value.trim(),
    body = $("#draftBody").value.trim();
  if (!recipient || !subject || !body) {
    toast("请填写收件人、主题和正文");
    return;
  }
  if (
    !confirm(
      "确认从 " +
        ($("#draftSender").textContent ?? "").split(" · ")[0].replace("发件人：", "") +
        " 发送给 " +
        recipient +
        "？",
    )
  )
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
  } catch (e) {
    toast(errorMessage(e) + "。若需重试，请重新生成草稿。");
  } finally {
    button.disabled = false;
    button.textContent = "确认发送邮件";
  }
};
