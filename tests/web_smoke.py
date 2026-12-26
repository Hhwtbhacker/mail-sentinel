"""Browser integration test. Run from the repository root with Playwright installed."""

import os
import socket
import sys
import tempfile
import threading
import time
from contextlib import contextmanager
from pathlib import Path
from unittest.mock import patch

import uvicorn
from cryptography.fernet import Fernet
from playwright.sync_api import expect, sync_playwright

sys.path.insert(0, str(Path.cwd()))


@contextmanager
def serve(app):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        server = uvicorn.Server(uvicorn.Config(app, log_level="warning"))
        thread = threading.Thread(target=server.run, kwargs={"sockets": [sock]}, daemon=True)
        thread.start()
        try:
            for _ in range(200):
                if server.started:
                    break
                time.sleep(0.025)
            assert server.started
            yield f"http://127.0.0.1:{port}"
        finally:
            server.should_exit = True
            thread.join(timeout=5)


def run():
    from app.main import app

    mail = {
        "uid": "42",
        "recent": True,
        "sender": "alice@example.org",
        "subject": "测试邮件",
        "body_preview": "hello",
    }
    draft = {"subject": "测试主题", "body": "测试正文"}
    with (
        patch("app.monitor.fetch_unseen", return_value=[mail]),
        patch("app.monitor.triage", return_value=({}, None)),
        patch("app.monitor.push_to_user"),
        patch("app.api.assistant.chat_agent", return_value=("测试回复", None)),
        patch("app.api.outbound.draft_agent", return_value=(draft, None)),
        patch("app.api.outbound.send_qq_mail") as smtp,
        serve(app) as origin,
        sync_playwright() as pw,
    ):
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"))
        page = browser.new_page()
        errors = []
        page.on("pageerror", lambda exc: errors.append(str(exc)))
        page.goto(origin)
        page.click("#authSwitch")
        page.fill("[name=email]", "user@example.org")
        page.fill("[name=password]", "only-for-tests-123")
        page.click("#authSubmit")
        expect(page.locator("#dashboard")).to_be_visible()
        page.select_option("#themeSelect", "dark")
        page.reload()
        expect(page.locator("html")).to_have_attribute("data-theme", "dark")
        page.click(".add-box summary")
        page.fill("[name=address]", "demo@qq.com")
        page.fill("[name=secret]", "mock-secret")
        page.click("#mailboxForm button")
        expect(page.locator("#mailboxCount")).to_have_text("1")
        expect(page.locator("#unreadCount")).to_have_text("1", timeout=15000)
        page.click("#markAllRead")
        expect(page.locator("#unreadCount")).to_have_text("0")
        page.fill("#apiKey", "mock-key-12345")
        page.click("#keyForm button")
        expect(page.locator("#keyStatus")).to_have_text("已配置")
        page.click("#summaryToggle")
        page.fill("#chatInput", "测试")
        page.click("#chatSend")
        expect(page.locator("#chatMessages")).to_contain_text("测试回复")
        page.click("#compose summary")
        page.fill("#draftRecipient", "test@example.org")
        page.fill("#draftPrompt", "问候")
        page.click("#draftGenerate")
        expect(page.locator("#draftSubject")).to_have_value(draft["subject"])
        smtp.assert_not_called()
        page.fill("#draftBody", "人工修改")
        page.once("dialog", lambda dialog: dialog.accept())
        page.click("#draftSend")
        expect(page.locator("#draftPreview")).to_be_hidden()
        smtp.assert_called_once_with(
            "demo@qq.com", "mock-secret", "test@example.org", draft["subject"], "人工修改"
        )
        page.click("#logoutBtn")
        expect(page.locator("#authView")).to_be_visible()
        assert not errors, errors
        browser.close()
        print("Web smoke passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        os.environ.update(
            DB_PATH=str(Path(tmp) / "test.db"),
            COOKIE_SECURE="false",
            PUBLIC_ORIGIN="",
            DATA_ENCRYPTION_KEY=Fernet.generate_key().decode(),
            SESSION_SECRET="local-test",
        )
        run()
