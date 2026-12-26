# 邮箱总管 · Rust 实验版

Rust 后端使用 Axum、Tokio、SQLite。网页交互由 Rust 编译为 WebAssembly，沿用原版 HTML 和 CSS。浏览器通过 wasm-bindgen 生成的胶水代码加载页面，Web Push 注册与 Service Worker 保留 JavaScript。Android 仍为原有测试 APK。

## 启动

本项目在 WSL Linux、Rust 1.100.1 上验证。需要 Cargo、C 编译器、pkg-config 和 OpenSSL 开发库。已包含编译后的网页，无需 Node.js 即可运行。

在项目根目录执行以下命令。已有 .env 时跳过初始化，初始化命令不会覆盖现有文件。

    cargo run --locked -- init
    cargo run --locked

打开 http://127.0.0.1:8010 ，健康检查地址为 http://127.0.0.1:8010/health 。首次启动会创建 data/app.db。Rust 版使用 mail_rust_session 登录 Cookie，避免与同一主机上的其他版本冲突。Bearer 令牌可用于 API。SQLite 文件、密钥和会话默认独立。

更改端口时一并设置 BIND 和 PUBLIC_ORIGIN。默认值只用于本机开发。HTTPS 部署应设 COOKIE_SECURE=true、正确的 PUBLIC_ORIGIN 和反向代理。凭据由 DATA_ENCRYPTION_KEY 加密，SESSION_SECRET 用于会话。不要提交或公开 .env、data/。若项目位于 Windows 挂载盘，请通过 Windows 文件权限限制凭据和数据库访问，也可以把配置与 DB_PATH 放到私有目录。不要同时运行两个实例轮询同一批账号或共享数据库。旧数据仅在副本上验证，需配套使用原有密钥。

## 源码与构建

- src/main.rs、src/api.rs 处理服务启动、SQLite 初始化和接口路由。
- src/account.rs、src/oauth.rs 管理会话、Argon2、Fernet 和第三方授权。Google 与 Microsoft 回调为 /api/oauth/google/callback 和 /api/oauth/microsoft/callback。
- src/mail.rs 负责 IMAP 轮询、邮件解析、验证码、去重和 QQ SMTP 发信。约每 5 秒调度，检查最近 100 个 UID，收件时间窗口为 48 小时。
- src/agent.rs 通过 DeepSeek HTTP 工具调用完成邮件分析、聊天和草稿。Web 页面配置用户 API Key，AI 总结默认关闭。聊天工具过滤已识别的验证码提醒。
- src/push.rs 支持 VAPID Web Push。仅允许常见浏览器的推送域名，使用自建服务前需评估并调整允许列表。
- frontend/src/ 存放 Rust 网页源码。web/ui.js 和 web/ui_bg.wasm 是构建产物，web/start.js 负责加载和浏览器推送注册。

修改前端后从项目根目录重建。wasm-bindgen-cli 版本必须与 frontend/Cargo.lock 一致。

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version 0.2.105 --locked
    sh build-web.sh

## 测试

    cargo test --locked
    cargo clippy --all-targets -- -D warnings
    cargo clippy --manifest-path frontend/Cargo.toml --target wasm32-unknown-unknown -- -D warnings

浏览器测试额外依赖 Node.js、Playwright Core 和本机 Chromium。用实际路径替换下面的示例。

    npm ci
    CHROMIUM_PATH=/path/to/chromium cargo test browser -- --ignored

浏览器测试通过临时端口和独立 SQLite 启动测试服务，模拟收件、AI 和 SMTP。常规测试覆盖验证码、重复邮件、账号隔离、发送去重、OAuth 状态与令牌轮换、会话以及 Python 合成凭据。真实邮箱、第三方授权、DeepSeek、推送送达和 Android 尚未联调。接口沿用原版 24 个方法与路径组合，错误响应、校验和模型结果可能有差异。Cargo 对间接依赖 imap-proto 0.10.2 提示未来兼容性问题，升级 Rust 前请重新验证邮件接收。
