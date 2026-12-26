import re
import smtplib
import ssl
from email.message import EmailMessage
from email.utils import formatdate, make_msgid

from fastapi import HTTPException


def validated_recipient(value):
    address = value.strip()
    if not re.fullmatch(r"[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+", address):
        raise HTTPException(422, "收件人邮箱地址无效；目前每封邮件仅支持一个收件人")
    return address


def send_qq_mail(sender, secret, recipient, subject, body):
    message = EmailMessage()
    message["From"] = sender
    message["To"] = recipient
    message["Subject"] = subject
    message["Date"] = formatdate(localtime=False)
    message["Message-ID"] = make_msgid(domain=sender.split("@", 1)[1])
    message.set_content(body)
    with smtplib.SMTP_SSL("smtp.qq.com", 465, timeout=25, context=ssl.create_default_context()) as smtp:
        smtp.login(sender, secret)
        smtp.send_message(message, from_addr=sender, to_addrs=[recipient])
