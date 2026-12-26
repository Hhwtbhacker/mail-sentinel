import os
from pathlib import Path

BASE = Path(__file__).resolve().parent.parent
DB_PATH = os.getenv("DB_PATH", str(BASE / "data" / "app.db"))
ORIGIN = os.getenv("PUBLIC_ORIGIN", "").rstrip("/")
COOKIE_SECURE = os.getenv("COOKIE_SECURE", "true").lower() == "true"
FERNET_KEY = os.getenv("DATA_ENCRYPTION_KEY", "")
SESSION_SECRET = os.getenv("SESSION_SECRET", "")
if not FERNET_KEY or not SESSION_SECRET:
    raise RuntimeError("Set DATA_ENCRYPTION_KEY and SESSION_SECRET before startup")


PROVIDERS = {
    "qq": ("imap.qq.com", "password"),
    "google": ("imap.gmail.com", "oauth"),
    "microsoft": ("outlook.office365.com", "oauth"),
}
MAIL_URLS = {
    "qq": "https://mail.qq.com/",
    "google": "https://mail.google.com/mail/u/0/#inbox",
    "microsoft": "https://outlook.live.com/mail/0/",
}


CHECK_INTERVAL_SECONDS = 5
MAX_MAIL_AGE_SECONDS = 48 * 3600


OAUTH = {
    "google": {
        "authorize": "https://accounts.google.com/o/oauth2/v2/auth",
        "token": "https://oauth2.googleapis.com/token",
        "scope": "https://mail.google.com/",
        "key": "GOOGLE",
    },
    "microsoft": {
        "authorize": "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        "token": "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        "scope": "offline_access https://outlook.office.com/IMAP.AccessAsUser.All",
        "key": "MICROSOFT",
    },
}
