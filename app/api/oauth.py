import os
import secrets
import time
from urllib.parse import urlencode

import httpx
from fastapi import APIRouter, HTTPException, Request
from fastapi.responses import RedirectResponse

from app.config import OAUTH, ORIGIN
from app.database import db
from app.schemas import OAuthInput
from app.security import clean_email, current_user, digest, enc, require_origin

router = APIRouter()


@router.post("/api/oauth/{provider}/start")
def oauth_start(provider: str, body: OAuthInput, request: Request):
    require_origin(request)
    user = current_user(request)
    if provider not in OAUTH:
        raise HTTPException(404, "不支持的服务")
    cfg = OAUTH[provider]
    client_id = os.getenv(cfg["key"] + "_CLIENT_ID", "")
    if not client_id or not ORIGIN:
        raise HTTPException(503, "管理员尚未配置 OAuth")
    address = clean_email(body.address)
    state = secrets.token_urlsafe(32)
    with db() as con:
        con.execute(
            "INSERT INTO oauth_states VALUES (?,?,?,?,?)",
            (digest(state), user["id"], provider, address, int(time.time()) + 600),
        )
    params = {
        "client_id": client_id,
        "response_type": "code",
        "redirect_uri": f"{ORIGIN}/api/oauth/{provider}/callback",
        "scope": cfg["scope"],
        "state": state,
        "login_hint": address,
    }
    if provider == "google":
        params.update(access_type="offline", prompt="consent")
    return {"url": cfg["authorize"] + "?" + urlencode(params)}


@router.get("/api/oauth/{provider}/callback")
async def oauth_callback(provider: str, state: str = "", code: str = "", error: str = ""):
    if provider not in OAUTH or not state or not code or error:
        return RedirectResponse("/?oauth=failed")
    with db() as con:
        row = con.execute(
            "SELECT * FROM oauth_states WHERE state_hash=? AND provider=? AND expires_at>?",
            (digest(state), provider, int(time.time())),
        ).fetchone()
        if row:
            con.execute("DELETE FROM oauth_states WHERE state_hash=?", (digest(state),))
    if not row:
        return RedirectResponse("/?oauth=failed")
    cfg = OAUTH[provider]
    try:
        async with httpx.AsyncClient(timeout=20) as client:
            res = await client.post(
                cfg["token"],
                data={
                    "client_id": os.getenv(cfg["key"] + "_CLIENT_ID", ""),
                    "client_secret": os.getenv(cfg["key"] + "_CLIENT_SECRET", ""),
                    "grant_type": "authorization_code",
                    "code": code,
                    "redirect_uri": f"{ORIGIN}/api/oauth/{provider}/callback",
                },
            )
        res.raise_for_status()
        refresh = res.json()["refresh_token"]
        with db() as con:
            con.execute(
                "INSERT INTO mailboxes(user_id,provider,address,secret,interval_minutes,next_check) VALUES (?,?,?,?,?,?) "
                "ON CONFLICT(user_id,provider,address) DO UPDATE SET secret=excluded.secret,next_check=excluded.next_check",
                (row["user_id"], provider, row["address"], enc(refresh), 30, int(time.time())),
            )
        return RedirectResponse("/?oauth=success")
    except Exception:
        return RedirectResponse("/?oauth=failed")
