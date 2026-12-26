import json
import os

from pywebpush import webpush

from app.database import db


def push_to_user(user_id, item):
    private = os.getenv("VAPID_PRIVATE_KEY", "")
    if not private:
        return
    with db() as con:
        subs = con.execute(
            "SELECT id,payload FROM push_subscriptions WHERE user_id=?", (user_id,)
        ).fetchall()
    for sub in subs:
        try:
            webpush(
                subscription_info=json.loads(sub["payload"]),
                data=json.dumps(
                    {
                        "title": item["subject"],
                        "body": "收件邮箱："
                        + item.get("address", "未知邮箱")
                        + "\n"
                        + (item.get("summary") or item["reason"]),
                    },
                    ensure_ascii=False,
                ),
                vapid_private_key=private,
                vapid_claims={"sub": os.getenv("VAPID_SUBJECT", "mailto:admin@example.com")},
            )
        except Exception:
            pass
