import os
import sqlite3
import time

from argon2.exceptions import VerifyMismatchError
from fastapi import APIRouter, HTTPException, Request, Response

from app.database import db
from app.schemas import AuthInput, KeyInput, SummarySetting
from app.security import (
    clean_email,
    current_user,
    digest,
    enc,
    hasher,
    issue_session,
    require_origin,
)

router = APIRouter()


LOGIN_FAILURES = {}


@router.post("/api/register")
def register(body: AuthInput, response: Response):
    address = clean_email(body.email)
    if len(body.password) < 12:
        raise HTTPException(422, "密码至少 12 位")
    try:
        with db() as con:
            cursor = con.execute(
                "INSERT INTO users(email,password_hash,created_at) VALUES (?,?,?)",
                (address, hasher.hash(body.password), int(time.time())),
            )
            user_id = cursor.lastrowid
    except sqlite3.IntegrityError:
        raise HTTPException(409, "该账号已注册")
    token = issue_session(response, user_id)
    return {"email": address, "token": token}


@router.post("/api/login")
def login(body: AuthInput, response: Response):
    address = clean_email(body.email)
    now = time.monotonic()
    attempts = [t for t in LOGIN_FAILURES.get(address, []) if now - t < 600]
    if len(attempts) >= 6:
        raise HTTPException(429, "尝试次数过多，请稍后再试")
    with db() as con:
        row = con.execute("SELECT * FROM users WHERE email=?", (address,)).fetchone()
    try:
        if not row:
            raise VerifyMismatchError()
        hasher.verify(row["password_hash"], body.password)
    except VerifyMismatchError:
        attempts.append(now)
        LOGIN_FAILURES[address] = attempts
        raise HTTPException(401, "邮箱或密码错误")
    LOGIN_FAILURES.pop(address, None)
    token = issue_session(response, row["id"])
    return {"email": address, "token": token}


@router.post("/api/logout")
def logout(request: Request, response: Response):
    require_origin(request)
    token = (
        request.cookies.get("session")
        or request.headers.get("Authorization", "").removeprefix("Bearer ").strip()
    )
    if token:
        with db() as con:
            con.execute("DELETE FROM sessions WHERE token_hash=?", (digest(token),))
    response.delete_cookie("session")
    return {"ok": True}


@router.get("/api/me")
def me(request: Request):
    user = current_user(request)
    return {
        "email": user["email"],
        "has_api_key": bool(user["api_key"]),
        "body_summary_enabled": bool(user["body_summary_enabled"]),
        "push_public_key": os.getenv("VAPID_PUBLIC_KEY", ""),
        "oauth_google": bool(os.getenv("GOOGLE_CLIENT_ID") and os.getenv("GOOGLE_CLIENT_SECRET")),
        "oauth_microsoft": bool(os.getenv("MICROSOFT_CLIENT_ID") and os.getenv("MICROSOFT_CLIENT_SECRET")),
    }


@router.put("/api/settings/api-key")
def save_key(body: KeyInput, request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        con.execute("UPDATE users SET api_key=? WHERE id=?", (enc(body.api_key.strip()), user["id"]))
    return {"ok": True}


@router.delete("/api/settings/api-key")
def remove_key(request: Request):
    require_origin(request)
    user = current_user(request)
    with db() as con:
        con.execute("UPDATE users SET api_key=NULL,body_summary_enabled=0 WHERE id=?", (user["id"],))
    return {"ok": True}


@router.put("/api/settings/body-summary")
def set_body_summary(body: SummarySetting, request: Request):
    require_origin(request)
    user = current_user(request)
    if body.enabled and not user["api_key"]:
        raise HTTPException(422, "请先设置 DeepSeek API Key")
    with db() as con:
        con.execute("UPDATE users SET body_summary_enabled=? WHERE id=?", (int(body.enabled), user["id"]))
    return {"enabled": body.enabled}
