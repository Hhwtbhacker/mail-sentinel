import json
import time

from fastapi import APIRouter, HTTPException, Request

from app.config import MAIL_URLS
from app.database import db
from app.schemas import PushInput
from app.security import current_user, require_origin

router = APIRouter()


@router.get("/api/reminders")
def reminders(request: Request):
    user = current_user(request)
    with db() as con:
        rows = con.execute(
            "SELECT reminders.id,mailboxes.address,mailboxes.provider,reminders.sender,reminders.subject,reminders.reason,reminders.summary,"
            "reminders.priority,reminders.created_at,reminders.read_at,token_usage.input_tokens,token_usage.output_tokens,token_usage.total_tokens FROM reminders "
            "JOIN mailboxes ON mailboxes.id=reminders.mailbox_id "
            "LEFT JOIN token_usage ON token_usage.mailbox_id=reminders.mailbox_id AND token_usage.uid=reminders.uid "
            "WHERE reminders.user_id=? ORDER BY reminders.created_at DESC LIMIT 100",
            (user["id"],),
        ).fetchall()
    return [{**dict(x), "mail_url": MAIL_URLS.get(x["provider"], "https://mail.qq.com/")} for x in rows]


@router.post("/api/reminders/read-all")
def mark_all_read(request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        result = con.execute(
            "UPDATE reminders SET read_at=? WHERE user_id=? AND read_at IS NULL",
            (int(time.time()), user["id"]),
        )
    return {"ok": True, "updated": result.rowcount}


@router.post("/api/reminders/{reminder_id}/read")
def mark_read(reminder_id: int, request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        con.execute(
            "UPDATE reminders SET read_at=? WHERE id=? AND user_id=?",
            (int(time.time()), reminder_id, user["id"]),
        )
    return {"ok": True}


@router.post("/api/push")
def subscribe(body: PushInput, request: Request):
    require_origin(request)
    user = current_user(request)
    if not body.endpoint.startswith("https://") or len(body.endpoint) > 2000:
        raise HTTPException(422, "订阅地址无效")
    payload = json.dumps(body.model_dump())
    with db() as con:
        con.execute(
            "INSERT INTO push_subscriptions(user_id,endpoint,payload) VALUES (?,?,?) "
            "ON CONFLICT(endpoint) DO UPDATE SET user_id=excluded.user_id,payload=excluded.payload",
            (user["id"], body.endpoint, payload),
        )
    return {"ok": True}
