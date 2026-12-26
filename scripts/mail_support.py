"""Shared parsing and database helpers for the optional offline maintenance scripts."""
import email
import os
import re
import sqlite3
from contextlib import contextmanager
from email import policy
from html.parser import HTMLParser
from pathlib import Path

from cryptography.fernet import Fernet

BASE = Path(__file__).resolve().parent.parent
DB_PATH = os.getenv("DB_PATH", str(BASE / "data" / "app.db"))


def dec(value):
    return Fernet(os.environ["DATA_ENCRYPTION_KEY"].encode()).decrypt(value.encode()).decode()


@contextmanager
def db():
    Path(DB_PATH).parent.mkdir(parents=True, exist_ok=True)
    con = sqlite3.connect(DB_PATH, timeout=30)
    con.row_factory = sqlite3.Row
    con.execute("PRAGMA foreign_keys=ON")
    try:
        yield con
        con.commit()
    finally:
        con.close()


class TextOnly(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []
        self.skip = 0

    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style"):
            self.skip += 1

    def handle_endtag(self, tag):
        if tag in ("script", "style") and self.skip:
            self.skip -= 1

    def handle_data(self, data):
        if not self.skip:
            self.parts.append(data)


def body_preview(raw):
    try:
        message = email.message_from_bytes(raw, policy=policy.default)
        part = message.get_body(preferencelist=("plain", "html"))
        if part is None or part.get_content_disposition() == "attachment":
            return ""
        content = part.get_content()
        if not isinstance(content, str):
            return ""
        if part.get_content_type() == "text/html":
            parser = TextOnly()
            parser.feed(content)
            content = " ".join(parser.parts)
        return " ".join(content.split())[:2000]
    except Exception:
        return ""


def is_verification_mail(item):
    subject = item.get("subject", "").lower()
    subject_matches = any(term in subject for term in (
        "验证码", "校验码", "动态码", "一次性密码", "登录代码", "认证码", "身份验证", "电子邮件验证",
        "verification code", "security code", "one-time code", "otp code", "login code", "sign-in code",
        "guard code", "passcode", "2fa",
    ))
    return subject_matches or verification_code(item, allow_fallback=False) is not None


def verification_code(item, allow_fallback=True):
    body = item.get("body_preview", "").strip()
    if re.fullmatch(r"\d{4,8}", body):
        return body
    text = item.get("subject", "") + " " + body
    pattern = (r"(?:验证码|校验码|动态码|登录代码|认证码|verification code|security code|"
               r"one.time code|login code|sign.in code|guard code|passcode|otp(?: code)?)"
               r"\s*(?:为|是|[:：#-]|is)?\s*((?=[A-Za-z0-9]*\d)[A-Za-z0-9]{4,8})(?![A-Za-z0-9])")
    match = re.search(pattern, text, re.IGNORECASE)
    if match:
        return match.group(1)
    if allow_fallback:
        plain_body = re.sub(r"https?://\S+", "", body, flags=re.IGNORECASE)
        numbers = re.findall(r"(?<![A-Za-z0-9])\d{6,8}(?![A-Za-z0-9])", plain_body)
        if len(numbers) == 1:
            return numbers[0]
    return None


def verification_summary(item):
    code = verification_code(item)
    return "验证码：" + code if code else "验证邮件未找到明确的验证码，请在原邮箱核实"
