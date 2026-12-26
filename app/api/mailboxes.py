import sqlite3
import time

from fastapi import APIRouter, HTTPException, Request

from app.database import db
from app.monitor import check_box
from app.schemas import MailboxInput
from app.security import clean_email, current_user, enc, require_origin

router = APIRouter()


@router.get("/api/mailboxes")
def mailboxes(request: Request):
    user = current_user(request)
    with db() as con:
        rows = con.execute(
            "SELECT id,provider,address,interval_minutes,next_check,last_check,last_error "
            "FROM mailboxes WHERE user_id=? ORDER BY id DESC",
            (user["id"],),
        ).fetchall()
    return [dict(x) for x in rows]


@router.post("/api/mailboxes")
def add_mailbox(body: MailboxInput, request: Request):
    require_origin(request)
    user = current_user(request)
    if body.provider != "qq":
        raise HTTPException(422, "Gmail 和 Outlook 请使用 OAuth 授权")
    address = clean_email(body.address)
    if not address.endswith(("@qq.com", "@foxmail.com")):
        raise HTTPException(422, "QQ 邮箱地址无效")
    try:
        with db() as con:
            con.execute(
                "INSERT INTO mailboxes(user_id,provider,address,secret,interval_minutes,next_check) VALUES (?,?,?,?,?,?)",
                (user["id"], "qq", address, enc(body.secret), body.interval_minutes, int(time.time())),
            )
    except sqlite3.IntegrityError:
        raise HTTPException(409, "邮箱已添加")
    return {"ok": True}


@router.delete("/api/mailboxes/{box_id}")
def delete_mailbox(box_id: int, request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        con.execute("DELETE FROM mailboxes WHERE id=? AND user_id=?", (box_id, user["id"]))
    return {"ok": True}


@router.post("/api/mailboxes/{box_id}/check")
async def check_now(box_id: int, request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        row = con.execute(
            "SELECT * FROM mailboxes WHERE id=? AND user_id=?", (box_id, user["id"])
        ).fetchone()
    if not row:
        raise HTTPException(404, "邮箱不存在")
    if row["last_check"] and int(time.time()) - row["last_check"] < 60:
        raise HTTPException(429, "请等待一分钟后再次检查")
    await check_box(dict(row))
    return {"ok": True}
