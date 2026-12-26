import email
import imaplib
import os
import time

import httpx

from app.config import OAUTH, PROVIDERS
from app.database import db
from app.security import dec, enc
from app.services.parsing import body_preview, decode_text, message_is_recent

IMAP_CLIENTS = {}


def close_imap_client(box_id):
    client = IMAP_CLIENTS.pop(box_id, None)
    if client:
        try:
            client.logout()
        except Exception:
            pass


def fetch_unseen(box, credential, skip_uids=None, include_body=False):
    imaplib._MAXLINE = 10_000_000
    persistent = box["provider"] == "qq"
    client = IMAP_CLIENTS.get(box["id"]) if persistent else None
    try:
        if client is None:
            client = imaplib.IMAP4_SSL(PROVIDERS[box["provider"]][0], 993, timeout=20)
            if persistent:
                client.login(box["address"], credential)
            else:
                auth = f"user={box['address']}\x01auth=Bearer {credential}\x01\x01"
                client.authenticate("XOAUTH2", lambda _: auth.encode())
            status, _ = client.select("INBOX", readonly=True)
            if status != "OK":
                raise RuntimeError("无法打开收件箱")
            if persistent:
                IMAP_CLIENTS[box["id"]] = client
        status, data = client.uid("search", None, "ALL")
        if status != "OK":
            raise RuntimeError("无法查询未读邮件")
        items = []
        now = int(time.time())
        skip_uids = skip_uids or set()
        for uid in data[0].split()[-100:]:
            if uid.decode() in skip_uids:
                continue
            status, raw = client.uid(
                "fetch", uid, "(INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])"
            )
            if status != "OK" or not raw or not isinstance(raw[0], tuple):
                continue
            msg = email.message_from_bytes(raw[0][1])
            received = imaplib.Internaldate2tuple(raw[0][0])
            received_at = int(time.mktime(received)) if received else None
            item = {
                "uid": uid.decode(),
                "sender": decode_text(msg.get("From")),
                "subject": decode_text(msg.get("Subject")) or "（无主题）",
                "date": msg.get("Date", "")[:100],
                "received_at": received_at,
            }
            item["recent"] = message_is_recent(item["date"], received_at, now)
            if item["recent"]:
                status, raw_body = client.uid("fetch", uid, "(BODY.PEEK[]<0.32768>)")
                item["body_preview"] = (
                    body_preview(raw_body[0][1])
                    if status == "OK" and raw_body and isinstance(raw_body[0], tuple)
                    else ""
                )
            items.append(item)
        return items
    except Exception:
        if persistent:
            close_imap_client(box["id"])
        raise
    finally:
        if not persistent and client:
            try:
                client.logout()
            except Exception:
                pass


async def access_token(box):
    if box["provider"] == "qq":
        return dec(box["secret"])
    provider = box["provider"]
    cfg = OAUTH[provider]
    secret = dec(box["secret"])
    async with httpx.AsyncClient(timeout=20) as client:
        res = await client.post(
            cfg["token"],
            data={
                "client_id": os.getenv(cfg["key"] + "_CLIENT_ID", ""),
                "client_secret": os.getenv(cfg["key"] + "_CLIENT_SECRET", ""),
                "grant_type": "refresh_token",
                "refresh_token": secret,
                "scope": cfg["scope"],
            },
        )
    res.raise_for_status()
    data = res.json()
    if data.get("refresh_token") and data["refresh_token"] != secret:
        with db() as con:
            con.execute("UPDATE mailboxes SET secret=? WHERE id=?", (enc(data["refresh_token"]), box["id"]))
    return data["access_token"]
