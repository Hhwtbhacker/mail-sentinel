import asyncio
import time

from app.agents.triage import triage
from app.config import CHECK_INTERVAL_SECONDS
from app.database import db
from app.security import dec
from app.services.inbox import access_token, fetch_unseen
from app.services.parsing import is_verification_mail, verification_summary
from app.services.push import push_to_user

CHECK_LOCKS = {}
RUNNING_BOXES = set()


ENRICH_TASKS = set()
ENRICH_LIMIT = asyncio.Semaphore(2)


async def check_box(box):
    async with CHECK_LOCKS.setdefault(box["id"], asyncio.Lock()):
        await _check_box(box)


async def enrich_reminder(box, message, api_key):
    async with ENRICH_LIMIT:
        try:
            decisions, usage = await asyncio.to_thread(triage, [message], api_key)
            decision = decisions.get(message["uid"])
            with db() as con:
                if usage:
                    con.execute(
                        "INSERT OR IGNORE INTO token_usage(user_id,mailbox_id,uid,address,subject,input_tokens,output_tokens,total_tokens,created_at) "
                        "VALUES (?,?,?,?,?,?,?,?,?)",
                        (
                            box["user_id"],
                            box["id"],
                            message["uid"],
                            box["address"],
                            message["subject"],
                            usage["input_tokens"],
                            usage["output_tokens"],
                            usage["total_tokens"],
                            int(time.time()),
                        ),
                    )
                if decision:
                    priority, reason, summary = decision
                    con.execute(
                        "UPDATE reminders SET priority=?,reason=?,summary=? WHERE mailbox_id=? AND uid=?",
                        (
                            priority,
                            reason,
                            summary or message.get("body_preview", "")[:100],
                            box["id"],
                            message["uid"],
                        ),
                    )
        except Exception:
            # The immediate reminder and its local summary remain available.
            pass


async def _check_box(box):
    now = int(time.time())
    try:
        with db() as con:
            user = con.execute(
                "SELECT api_key,body_summary_enabled FROM users WHERE id=?", (box["user_id"],)
            ).fetchone()
            existing = {
                r["uid"]
                for r in con.execute("SELECT uid FROM processed_messages WHERE mailbox_id=?", (box["id"],))
            }
        token = await access_token(box)
        arrivals = await asyncio.to_thread(
            fetch_unseen, box, token, existing, bool(user["body_summary_enabled"])
        )
        if arrivals:
            api_key = dec(user["api_key"]) if user["api_key"] else None
            for m in arrivals:
                if not m["recent"]:
                    with db() as con:
                        con.execute(
                            "INSERT OR IGNORE INTO processed_messages(mailbox_id,uid) VALUES (?,?)",
                            (box["id"], m["uid"]),
                        )
                    continue
                otp = is_verification_mail(m)
                priority = "high" if otp else "normal"
                reason = "新验证码邮件，请及时核对" if otp else "收到新邮件"
                summary = (
                    verification_summary(m)
                    if otp
                    else (
                        (m.get("body_preview", "")[:100] if user["body_summary_enabled"] else "")
                        or "新邮件，点击查看原文"
                    )
                )
                with db() as con:
                    con.execute(
                        "INSERT OR IGNORE INTO processed_messages(mailbox_id,uid) VALUES (?,?)",
                        (box["id"], m["uid"]),
                    )
                    cursor = con.execute(
                        "INSERT OR IGNORE INTO reminders(user_id,mailbox_id,uid,sender,subject,reason,priority,created_at,summary) "
                        "VALUES (?,?,?,?,?,?,?,?,?)",
                        (
                            box["user_id"],
                            box["id"],
                            m["uid"],
                            m["sender"],
                            m["subject"],
                            reason,
                            priority,
                            int(time.time()),
                            summary,
                        ),
                    )
                if cursor.rowcount:
                    task = asyncio.create_task(
                        asyncio.to_thread(
                            push_to_user,
                            box["user_id"],
                            {**m, "address": box["address"], "reason": reason, "summary": summary},
                        )
                    )
                    ENRICH_TASKS.add(task)
                    task.add_done_callback(ENRICH_TASKS.discard)
                    if api_key and not otp:
                        agent_message = (
                            m
                            if user["body_summary_enabled"]
                            else {key: value for key, value in m.items() if key != "body_preview"}
                        )
                        task = asyncio.create_task(enrich_reminder(box, agent_message, api_key))
                        ENRICH_TASKS.add(task)
                        task.add_done_callback(ENRICH_TASKS.discard)
        with db() as con:
            con.execute(
                "UPDATE mailboxes SET last_check=?, next_check=?, last_error=NULL WHERE id=?",
                (now, int(time.time()) + CHECK_INTERVAL_SECONDS, box["id"]),
            )
    except Exception as exc:
        with db() as con:
            con.execute(
                "UPDATE mailboxes SET last_check=?, next_check=?, last_error=? WHERE id=?",
                (now, int(time.time()) + CHECK_INTERVAL_SECONDS, str(exc)[:200], box["id"]),
            )


async def scheduler():
    while True:
        with db() as con:
            boxes = [
                dict(x)
                for x in con.execute(
                    "SELECT * FROM mailboxes WHERE next_check<=? LIMIT 20", (int(time.time()),)
                )
            ]
        for box in boxes:
            if box["id"] in RUNNING_BOXES:
                continue
            RUNNING_BOXES.add(box["id"])
            task = asyncio.create_task(check_box(box))
            task.add_done_callback(lambda done, box_id=box["id"]: RUNNING_BOXES.discard(box_id))
        await asyncio.sleep(CHECK_INTERVAL_SECONDS)
