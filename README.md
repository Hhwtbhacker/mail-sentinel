# 邮箱总管 · TypeScript 实验版

独立的 Node.js 项目。前端沿用原生 DOM 和 Service Worker，后端用 Express 5 和 node:sqlite。Node 直接加载 TypeScript，启动时无需 Python。

## 本地运行

使用 Node.js 24.12 或更高版本。在新副本的项目根目录运行以下命令。已有 .env 时跳过初始化，初始化脚本不会覆盖现有密钥。

    npm ci
    npm run init
    npm run build
    npm start

打开 http://127.0.0.1:8000 。默认仅监听本机，使用独立的 data/app.db。更换端口时同步修改 PORT 和 PUBLIC_ORIGIN。切勿将本地 HTTP 和 COOKIE_SECURE=false 配置直接用于公网。HTTPS 环境需设置准确的 PUBLIC_ORIGIN 和 COOKIE_SECURE=true。

QQ 邮箱需要专用授权码。按需填写 .env 中的 OAuth 和 VAPID 参数，回调路径为 /api/oauth/google/callback 和 /api/oauth/microsoft/callback。DeepSeek 密钥由登录用户在网页内录入。不要提交 .env 或 data/。测试使用临时数据，不需要真实账号。

## 代码导航

- frontend/ 为页面和 Service Worker 的严格模式 TS 源码。npm run build 检查全栈类型并更新 web/app.js 和 web/sw.js。
- backend/server.ts 挂载 API 和静态资源。backend/security.ts 处理 Argon2、Fernet、Cookie 与 Bearer 会话。
- backend/db.ts 和 schema.sql 初始化数据库。backend/mail.ts 处理邮箱、提醒、推送订阅。backend/oauth.ts 对接 Google 和 Microsoft。
- backend/monitor.ts 每 5 秒调度，保留最近 100 个 UID 和 48 小时收件窗口。QQ 复用 IMAP 连接。验证码本地提取，聊天工具排除验证码提醒。普通提醒先入库，再按用户设置分析。调度和并发控制在进程内，请使用单实例。
- backend/ai.ts 使用 DeepSeek 的工具调用接口，复用原版提示词。backend/assistant.ts 处理用量、聊天、草稿与确认发信。SMTP 仅支持 QQ。

## 验证与限制

    npm run typecheck
    npm test
    CHROMIUM_PATH=/path/to/chromium npm run test:browser

浏览器测试需要本地 Chromium。测试使用内存 SQLite，模拟 IMAP、OAuth 令牌服务、模型和 SMTP。真实供应商、Web Push、Android 和生产环境尚未联调。接口方法与路径沿用原版，未生成 FastAPI 的 OpenAPI 文档。模型编排、邮件解析、参数校验和具体错误提示可能有差异。Fernet 依赖的 crypto-js 已停止维护，正式上线前需评估替换。

新目录默认使用全新密钥。仅在隔离环境验证旧数据副本，配套使用原 DATA_ENCRYPTION_KEY 和 SESSION_SECRET。不要让两版同时轮询同一批真实账号或写入同一数据库。
