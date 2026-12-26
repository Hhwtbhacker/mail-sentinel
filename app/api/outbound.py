import asyncio
import re
import sqlite3
import time

from fastapi import APIRouter, HTTPException, Request

from app.agents.draft import draft_agent
from app.database import db
from app.schemas import DraftInput, SendMailInput
from app.security import current_user, dec, require_origin
from app.services.outbox import send_qq_mail, validated_recipient

router = APIRouter()


@router.post("/api/mail/draft")
async def generate_mail_draft(body: DraftInput, request: Request):
    require_origin(request)
    user = current_user(request)
    if not user["api_key"]:
        raise HTTPException(422, "请先配置 DeepSeek API Key")
    recipient = validated_recipient(body.recipient)
    with db() as con:
        box = con.execute(
            "SELECT address FROM mailboxes WHERE id=? AND user_id=? AND provider='qq'",
            (body.mailbox_id, user["id"]),
        ).fetchone()
    if not box:
        raise HTTPException(404, "请先连接一个 QQ 邮箱作为发件箱")
    try:
        draft, used = await asyncio.to_thread(
            draft_agent,
            dec(user["api_key"]),
            box["address"],
            recipient,
            body.prompt.strip(),
            body.model,
            body.effort,
        )
    except Exception:
        raise HTTPException(502, "草稿生成失败，请稍后重试")
    if not draft.get("subject") or not draft.get("body"):
        raise HTTPException(502, "Agent 未生成完整草稿，请重新描述写作要求")
    with db() as con:
        con.execute(
            "INSERT INTO draft_usage(user_id,input_tokens,output_tokens,total_tokens,created_at) VALUES (?,?,?,?,?)",
            (
                user["id"],
                used["input_tokens"] if used else None,
                used["output_tokens"] if used else None,
                used["total_tokens"] if used else None,
                int(time.time()),
            ),
        )
    return {
        "sender": box["address"],
        "recipient": recipient,
        "subject": draft["subject"],
        "body": draft["body"],
        "usage": used,
    }


@router.post("/api/mail/send")
async def send_mail(body: SendMailInput, request: Request):
    require_origin(request)
    user = current_user(request)
    recipient = validated_recipient(body.recipient)
    subject = body.subject.strip()
    content = body.body.strip()
    if not subject or "\r" in subject or "\n" in subject or not content:
        raise HTTPException(422, "邮件主题或正文无效")
    if not re.fullmatch(r"[A-Za-z0-9_-]{20,100}", body.request_id):
        raise HTTPException(422, "发送请求标识无效")
    with db() as con:
        box = con.execute(
            "SELECT id,address,secret FROM mailboxes WHERE id=? AND user_id=? AND provider='qq'",
            (body.mailbox_id, user["id"]),
        ).fetchone()
        if not box:
            raise HTTPException(404, "发件箱不存在")
        now = int(time.time())
        count = con.execute(
            "SELECT COUNT(*) FROM outbound_mail WHERE user_id=? AND created_at>? AND status IN ('pending','sent')",
            (user["id"], now - 3600),
        ).fetchone()[0]
        if count >= 10:
            raise HTTPException(429, "每小时最多发送 10 封邮件")
        try:
            con.execute(
                "INSERT INTO outbound_mail(user_id,request_id,mailbox_id,recipient,subject,status,created_at) "
                "VALUES (?,?,?,?,?,'pending',?)",
                (user["id"], body.request_id, box["id"], recipient, subject, now),
            )
        except sqlite3.IntegrityError:
            raise HTTPException(409, "该发送请求已提交，请勿重复发送")
    try:
        await asyncio.to_thread(
            send_qq_mail, box["address"], dec(box["secret"]), recipient, subject, content
        )
    except Exception:
        with db() as con:
            con.execute(
                "UPDATE outbound_mail SET status='failed' WHERE user_id=? AND request_id=?",
                (user["id"], body.request_id),
            )
        raise HTTPException(502, "发送失败；请确认 QQ 邮箱已开启 SMTP，并检查原邮箱发件箱后再决定是否重试")
    with db() as con:
        con.execute(
            "UPDATE outbound_mail SET status='sent' WHERE user_id=? AND request_id=?",
            (user["id"], body.request_id),
        )
    return {"ok": True, "sender": box["address"], "recipient": recipient}
