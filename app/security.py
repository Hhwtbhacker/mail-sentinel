import hashlib
import secrets
import time

from argon2 import PasswordHasher
from cryptography.fernet import Fernet
from fastapi import HTTPException, Request, Response

from app.config import COOKIE_SECURE, FERNET_KEY, ORIGIN, SESSION_SECRET
from app.database import db

crypto = Fernet(FERNET_KEY.encode())
hasher = PasswordHasher()


def enc(value):
    return crypto.encrypt(value.encode()).decode()


def dec(value):
    return crypto.decrypt(value.encode()).decode()


def digest(value):
    return hashlib.sha256((SESSION_SECRET + value).encode()).hexdigest()


def current_user(request: Request):
    token = (
        request.cookies.get("session")
        or request.headers.get("Authorization", "").removeprefix("Bearer ").strip()
    )
    if not token:
        raise HTTPException(401, "请先登录")
    with db() as con:
        row = con.execute(
            "SELECT users.id, users.email, users.api_key, users.body_summary_enabled "
            "FROM sessions JOIN users ON users.id=sessions.user_id "
            "WHERE token_hash=? AND expires_at>?",
            (digest(token), int(time.time())),
        ).fetchone()
    if not row:
        raise HTTPException(401, "登录已失效")
    return dict(row)


def require_origin(request: Request):
    if request.cookies.get("session") and request.method not in ("GET", "HEAD"):
        origin = request.headers.get("origin", "")
        if ORIGIN and origin != ORIGIN:
            raise HTTPException(403, "请求来源不匹配")


def issue_session(response: Response, user_id: int):
    token = secrets.token_urlsafe(48)
    with db() as con:
        con.execute(
            "INSERT INTO sessions VALUES (?,?,?)", (digest(token), user_id, int(time.time()) + 30 * 86400)
        )
    response.set_cookie(
        "session", token, httponly=True, secure=COOKIE_SECURE, samesite="strict", max_age=30 * 86400
    )
    return token


def clean_email(value: str):
    value = value.strip().lower()
    if len(value) > 254 or "@" not in value or any(c.isspace() for c in value):
        raise HTTPException(422, "邮箱地址无效")
    return value
