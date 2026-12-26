import asyncio
import time
from contextlib import asynccontextmanager

from fastapi import FastAPI
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles

from app.agents.chat import chat_agent
from app.api import account, assistant, mailboxes, oauth, outbound, reminders
from app.config import BASE, CHECK_INTERVAL_SECONDS, DB_PATH
from app.database import db, init_db
from app.monitor import ENRICH_TASKS, _check_box, scheduler
from app.security import dec, digest, enc
from app.services.inbox import IMAP_CLIENTS, close_imap_client, fetch_unseen
from app.services.outbox import send_qq_mail
from app.services.parsing import (
    TextOnly,
    body_preview,
    is_verification_mail,
    verification_summary,
)

# Keep the historical imports used by scripts and smoke tests.
__all__ = [
    "app",
    "chat_agent",
    "CHECK_INTERVAL_SECONDS",
    "DB_PATH",
    "db",
    "init_db",
    "ENRICH_TASKS",
    "_check_box",
    "dec",
    "digest",
    "enc",
    "close_imap_client",
    "fetch_unseen",
    "send_qq_mail",
    "TextOnly",
    "body_preview",
    "is_verification_mail",
    "verification_summary",
]


@asynccontextmanager
async def lifespan(app: FastAPI):
    init_db()
    with db() as con:
        con.execute("UPDATE mailboxes SET next_check=?", (int(time.time()),))
    task = asyncio.create_task(scheduler())
    yield
    task.cancel()
    try:
        await task
    except asyncio.CancelledError:
        pass
    if ENRICH_TASKS:
        await asyncio.gather(*ENRICH_TASKS, return_exceptions=True)
    for box_id in list(IMAP_CLIENTS):
        close_imap_client(box_id)


app = FastAPI(title="邮箱总管", docs_url=None, redoc_url=None, lifespan=lifespan)
app.mount("/assets", StaticFiles(directory=BASE / "web"), name="assets")


@app.get("/")
def home():
    return FileResponse(BASE / "web" / "index.html")


@app.get("/health")
def health():
    return {"ok": True}


app.include_router(account.router)
app.include_router(mailboxes.router)
app.include_router(reminders.router)
app.include_router(assistant.router)
app.include_router(outbound.router)
app.include_router(oauth.router)
