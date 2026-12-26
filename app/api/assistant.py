import asyncio
import time
from datetime import datetime
from zoneinfo import ZoneInfo

from fastapi import APIRouter, HTTPException, Request

from app.agents.chat import chat_agent
from app.database import db
from app.schemas import ChatInput
from app.security import current_user, dec, require_origin

router = APIRouter()


@router.get("/api/usage")
def usage(request: Request):
    user = current_user(request)
    local_now = datetime.now(ZoneInfo("Asia/Shanghai"))
    today_start = int(local_now.replace(hour=0, minute=0, second=0, microsecond=0).timestamp())
    with db() as con:
        totals = con.execute(
            "SELECT COALESCE(SUM(total_tokens),0) AS total_tokens, "
            "COALESCE(SUM(CASE WHEN created_at>=? THEN total_tokens ELSE 0 END),0) AS today_tokens, "
            "COUNT(*) AS analyzed_count, COUNT(total_tokens) AS measured_count "
            "FROM token_usage WHERE user_id=?",
            (today_start, user["id"]),
        ).fetchone()
        chat_totals = con.execute(
            "SELECT COALESCE(SUM(total_tokens),0) AS total_tokens, "
            "COALESCE(SUM(CASE WHEN created_at>=? THEN total_tokens ELSE 0 END),0) AS today_tokens "
            "FROM chat_messages WHERE user_id=? AND role='assistant'",
            (today_start, user["id"]),
        ).fetchone()
        draft_totals = con.execute(
            "SELECT COALESCE(SUM(total_tokens),0) AS total_tokens, "
            "COALESCE(SUM(CASE WHEN created_at>=? THEN total_tokens ELSE 0 END),0) AS today_tokens "
            "FROM draft_usage WHERE user_id=?",
            (today_start, user["id"]),
        ).fetchone()
        rows = con.execute(
            "SELECT id,address,subject,input_tokens,output_tokens,total_tokens,created_at "
            "FROM token_usage WHERE user_id=? ORDER BY created_at DESC,id DESC LIMIT 100",
            (user["id"],),
        ).fetchall()
    return {
        **dict(totals),
        "total_tokens": totals["total_tokens"] + chat_totals["total_tokens"] + draft_totals["total_tokens"],
        "today_tokens": totals["today_tokens"] + chat_totals["today_tokens"] + draft_totals["today_tokens"],
        "mail_tokens": totals["total_tokens"],
        "chat_tokens": chat_totals["total_tokens"],
        "draft_tokens": draft_totals["total_tokens"],
        "timezone": "Asia/Shanghai",
        "items": [dict(row) for row in rows],
    }


@router.get("/api/chat")
def chat_history(request: Request):
    user = current_user(request)
    with db() as con:
        rows = con.execute(
            "SELECT id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at "
            "FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 40",
            (user["id"],),
        ).fetchall()
    return list(reversed([dict(row) for row in rows]))


@router.post("/api/chat")
async def chat(body: ChatInput, request: Request):
    require_origin(request)
    user = current_user(request)
    if not user["api_key"]:
        raise HTTPException(422, "请先在智能设置中配置 DeepSeek API Key")
    message = body.message.strip()
    if not message:
        raise HTTPException(422, "请输入聊天内容")
    with db() as con:
        history = [
            dict(row)
            for row in con.execute(
                "SELECT role,content FROM chat_messages WHERE user_id=? ORDER BY id DESC LIMIT 12",
                (user["id"],),
            ).fetchall()
        ]
    try:
        reply, used = await asyncio.to_thread(
            chat_agent,
            user["id"],
            dec(user["api_key"]),
            list(reversed(history)),
            message,
            body.model,
            body.effort,
        )
    except Exception:
        raise HTTPException(502, "Agent 暂时无法回复，请稍后重试")
    if not reply:
        raise HTTPException(502, "Agent 未返回可显示的回复")
    now = int(time.time())
    with db() as con:
        con.execute(
            "INSERT INTO chat_messages(user_id,role,content,created_at) VALUES (?,?,?,?)",
            (user["id"], "user", message, now),
        )
        con.execute(
            "INSERT INTO chat_messages(user_id,role,content,model,effort,input_tokens,output_tokens,total_tokens,created_at) "
            "VALUES (?,?,?,?,?,?,?,?,?)",
            (
                user["id"],
                "assistant",
                reply,
                body.model,
                body.effort,
                used["input_tokens"] if used else None,
                used["output_tokens"] if used else None,
                used["total_tokens"] if used else None,
                now,
            ),
        )
    return {"reply": reply, "usage": used}
