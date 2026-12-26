from typing import Literal

from pydantic import BaseModel, Field


class AuthInput(BaseModel):
    email: str = Field(min_length=3, max_length=254)
    password: str = Field(min_length=1, max_length=128)


class KeyInput(BaseModel):
    api_key: str = Field(min_length=8, max_length=300)


class SummarySetting(BaseModel):
    enabled: bool


class MailboxInput(BaseModel):
    provider: str
    address: str
    secret: str = Field(min_length=8, max_length=300)
    interval_minutes: int = Field(default=30, ge=5, le=1440)


class OAuthInput(BaseModel):
    address: str
    interval_minutes: int = Field(default=30, ge=5, le=1440)


class PushInput(BaseModel):
    endpoint: str
    keys: dict


class ChatInput(BaseModel):
    message: str = Field(min_length=1, max_length=4000)
    model: Literal["deepseek-flash", "deepseek-v4-pro"] = "deepseek-flash"
    effort: Literal["none", "low", "high", "max"] = "none"


class DraftInput(BaseModel):
    mailbox_id: int
    recipient: str = Field(min_length=3, max_length=254)
    prompt: str = Field(min_length=1, max_length=4000)
    model: Literal["deepseek-flash", "deepseek-v4-pro"] = "deepseek-flash"
    effort: Literal["none", "low", "high", "max"] = "none"


class SendMailInput(BaseModel):
    mailbox_id: int
    recipient: str = Field(min_length=3, max_length=254)
    subject: str = Field(min_length=1, max_length=300)
    body: str = Field(min_length=1, max_length=10000)
    request_id: str = Field(min_length=20, max_length=100)
