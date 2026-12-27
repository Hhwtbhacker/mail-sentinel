# 邮箱总管 Mail Sentinel

主分支使用 Rust、Axum、Tokio 和 SQLite 提供后端服务。网页和 Service Worker 使用严格模式 TypeScript。Rust 服务直接提供已编译的网页，与原生 Android 客户端共用 REST API。

第一次读代码，建议从 [项目结构阅读指南](docs/architecture.md) 开始，跟踪首页刷新和后台收信两条流程。

## 本地运行

使用稳定版 Rust、Cargo、C 编译工具和 OpenSSL 开发库。Linux 上已使用 Rust 1.100.1 验证。进入仓库根目录后执行以下命令。

    cargo run --locked -- init
    cargo run --release --locked

第一条命令为全新安装生成 .env。已有 .env 时跳过，初始化程序不会覆盖它。默认地址为 http://127.0.0.1:8000 ，健康检查为 /health。数据库位于 data/app.db。修改 BIND 时同步修改 PUBLIC_ORIGIN。开发机默认 HTTP 配置仅限本机使用。

发布包已包含 web/app.js 和 web/sw.js。只运行服务时无需安装 Python 或 Node.js。

## 功能与目录

- src/account.rs 和 src/oauth.rs 处理 Argon2 密码验证、Fernet 凭据、Cookie 与 Bearer 会话。QQ 使用 IMAP 授权码，Google 和 Microsoft 使用 OAuth。
- src/mail.rs 每约 5 秒调度收件，复用 QQ 连接，按邮箱和 UID 去重。每次扫描最后 100 个 UID，仅处理近 48 小时内到达的邮件。先创建提醒，后台再更新优先级和摘要。验证码在本地提取，已识别的验证码提醒不传入聊天查询工具。
- src/agent.rs 通过 DeepSeek 工具调用处理分析、聊天和写信。正文总结需单独开启，最多使用 2,000 字片段。生成草稿和实际发信分开，确认后通过 QQ SMTP 发送，同一请求标识只能提交一次。
- src/api.rs 定义邮箱、提醒、用量和写信接口。src/push.rs 支持浏览器 Web Push，限制订阅端点为常见浏览器推送服务，兼容原版 PKCS#8 DER 和原始 P-256 私钥。
- frontend/ 包含 API 类型、页面、草稿和推送脚本源码。web/ 存放构建产物和静态资源。android/ 保留原生客户端。

## SQLite 连接池

HTTP 和后台任务共享 r2d2 连接池。DB_POOL_SIZE 默认 4，可设 1 到 32，空闲时至少保留 1 个连接。连接获取超时为 5 秒，池满超时返回 HTTP 503。每个连接启用外键、5 秒 SQLite busy timeout 和 48 条预处理语句缓存。磁盘数据库使用 WAL，启动时幂等补齐列和索引。IMAP、模型、OAuth、Web Push 和 SMTP 网络等待期间释放数据库连接。

在单实例部署下先使用默认值。SQLite 同时只允许一个写事务，提高连接上限可能增加内存和写竞争。DB_PATH 可指定其他可写位置。

## 从旧版升级

1. 先构建新二进制。在切换时停掉旧服务，备份整个 data/ 目录和 .env，保留原来的 DATA_ENCRYPTION_KEY、SESSION_SECRET 和推送密钥。旧库可直接使用，不要重新生成密钥。
2. 保持原有的 PUBLIC_ORIGIN，HTTPS 下设置 COOKIE_SECURE=true。登录 Cookie 沿用 session，Android 继续使用 Bearer。生产端不要同时运行两个邮箱调度实例。
3. 更新服务启动命令，确认 /health、登录和提醒正常。需要回退时停掉新服务，恢复旧提交、旧服务配置和备份。

## 构建与测试

修改网页时使用 Node.js 24 或更高版本，在仓库根目录执行以下命令。提交 TS 变更时一并更新 web/app.js 和 web/sw.js。

    npm ci
    npm run typecheck
    npm run build
    cargo test --locked
    cargo clippy --locked --all-targets -- -D warnings
    CHROMIUM_PATH=/path/to/chromium cargo test --locked browser -- --ignored

最后一条命令需要安装 Chromium。浏览器测试使用独立内存库和模拟的 IMAP、模型、SMTP，使用单连接池检查连接释放。scripts/ 下的旧数据诊断和维护工具可独立使用，按需安装 scripts/requirements.txt。部分工具会写入数据库，请先阅读脚本并备份。

## 部署

- systemd 使用 deploy/mail-sentinel.service，模板默认目录为 /home/hh/mail-sentinel。先在服务目录执行 cargo build --release --locked，确认二进制路径、服务用户和 .env 权限，安装或更新单元后执行 daemon-reload 并重启服务。deploy/Caddyfile 反向代理到 127.0.0.1:8000，按实际地址修改 Caddy 单元中的 SITE_DOMAIN。
- Docker Compose 通过多阶段 Dockerfile 构建网页和服务。先准备 .env 并设置 SITE_DOMAIN、PUBLIC_ORIGIN、COOKIE_SECURE，再执行 docker compose up -d --build。容器监听 0.0.0.0:8000，数据库挂载到 /data，Caddy 提供外部 HTTPS。使用域名时应按证书需求调整 Caddy 的 ACME 配置。
- 仅单进程运行调度器。上线前用自己的邮箱和模型密钥验证外部服务。当前 imap-proto 0.10.2 存在 Rust 未来兼容性警告，升级工具链前应复测收件。

## OAuth 配置

Google Cloud Console 创建 Web OAuth 客户端，授权重定向 URI 设为 https://1.95.120.199/api/oauth/google/callback，将 ID/Secret 填入 .env。请求 https://mail.google.com/ 范围与离线访问；公开给其他用户时可能需要 Google 应用验证。

Microsoft Entra 应用注册需要允许个人 Microsoft 账号或目标组织账号，添加 Exchange Online 委托权限 IMAP.AccessAsUser.All，授权重定向 URI 为 https://1.95.120.199/api/oauth/microsoft/callback，将 ID/Secret 填入 .env。应用还需 offline_access 以续签令牌。应用注册设置和租户策略可能影响是否能连接。

Google 文档：https://developers.google.com/workspace/gmail/imap/xoauth2-protocol
Microsoft 文档：https://learn.microsoft.com/en-us/exchange/client-developer/legacy-protocols/how-to-authenticate-an-imap-pop-smtp-application-by-using-oauth/

## Android APK

调试安装包生成位置：android/app/build/outputs/apk/debug/app-debug.apk。它是独立原生应用，可登录、添加 QQ 邮箱、设置 API Key、查看提醒、发系统通知。Gmail/Outlook 按钮打开系统浏览器完成 OAuth 授权。默认服务器地址为 https://1.95.120.199，登录页可修改。调试包可直接安装测试；正式发布需要自己的签名密钥。

从 0.2.0 版起，App 启动时自动读取 /assets/update.json，也可以点“检查 App 更新”。如有更高版本，会从同一 HTTPS 服务器下载 APK、核对 SHA-256、包名和版本号，再打开安卓系统安装界面。首次使用此功能需要手动安装 0.2.0 或更新版本一次；安卓可能要求允许邮箱总管安装未知来源应用，且每次安装都要用户确认，不会静默更新。

0.4.0 版新增安卓顶部横幅提醒。用户需要允许通知，并保持“重要邮件顶部提醒”频道处于高重要性；系统会按非精确的约 15 分钟周期检查，省电策略可能延迟提醒。服务端仅将最近 48 小时内收到且发出的未读邮件交给 Agent；历史未读邮件会标记为已检查，不再生成新提醒。已有提醒记录仍保留在列表中。

0.5.0 版开始按邮件逐封调用 DeepSeek，并保存接口返回的输入、输出、总 token 数。网页和安卓 App 展示累计、北京时间当天和每封邮件的用量，包含 Agent 忽略而未生成提醒的邮件。统计仅覆盖功能上线后的成功调用；旧用量无法追溯，接口未返回用量时会显示“用量未返回”。逐封调用可能比以前的批量调用消耗更多 token。

0.6.0 版新增网页和安卓聊天入口。用户可选择 DeepSeek Flash 或 V4 Pro，以及关闭、低、高、最高四档思考强度。聊天 Agent 仅可使用当前用户的提醒、邮箱检查状态和 token 统计三个只读工具；聊天记录按用户隔离，最近 12 条消息作为上下文。聊天 token 计入累计和今日用量，单封邮件用量列表仍只显示邮件 Agent 调用。使用前需配置 DeepSeek API Key。

0.7.0 版聊天记录改为最新在上，并新增邮件撰写：用户选择已连接的 QQ 发件箱、收件人和写作要求，Agent 生成纯文本草稿，用户可编辑主题、收件人和正文后点击确认发送。发送使用 QQ SMTP SSL 465 和该邮箱的授权码；请在 QQ 邮箱开启 IMAP/SMTP 服务。当前只支持单个收件人、无附件，每用户每小时最多发送 10 封。请求标识阻止重复提交，发送日志只保存发件箱 ID、收件人、主题、状态和时间，不保存已发送正文。草稿生成 token 计入累计和今日统计。

0.7.1 版修正聊天展示顺序：网页按时间正序显示，一问一答，新消息在底部；安卓按问答轮次倒序显示，最新一轮在顶部，但每轮仍先问后答。服务端存储与 Agent 上下文顺序不变。

0.8.0 版把服务器邮箱发现周期改为约 5 秒，QQ IMAP 连接复用，仅新邮件进入 Agent。验证码邮件优先用本地规则提取验证码并放入总结，不调用模型；提取不确定时提示打开原邮箱核实。安卓实时提醒服务开启时约每 5 秒同步，显示顶部横幅和常驻运行状态通知；Android 的电池优化与后台限制可能影响实际时效。网页提醒栏每 5 秒刷新。

0.8.1 版补充“登录代码”等验证码主题识别，并回填近期历史验证码邮件的总结（标注可能已过期）。邮件筛选改为非思考模式，缩短 Agent 响应时间。安卓移除常驻通知和前台服务：App 打开时约每 5 秒检查新提醒，出现顶部横幅并留在通知栏；App 关闭后使用系统非精确后台检查，无法保证即时到达。设置页可测试顶部弹窗。即时后台推送需要另行配置 Firebase Cloud Messaging。

0.8.2 版改为每约 5 秒扫描各邮箱最近邮件（包括已读），用实际到达时间判断是否为新邮件。所有新邮件先入提醒并显示本地摘要；验证码立即提取，普通邮件的 Agent 总结在后台更新，避免模型响应拖慢发现周期。安卓顶部通知显示总结。关闭 App 后即时提醒仍需 Firebase Cloud Messaging 配置。

0.8.3 版按用户要求取消顶部弹窗，改用普通通知栏频道；保留新邮件检查、验证码和普通邮件总结。Android 通知频道重要性安装后不能直接改，因此使用新频道 ID。

0.8.4 版识别正文只有 4–8 位数字、主题没有验证码字样的邮件；回填近期漏掉的验证码总结。网页版、PWA 名称、安卓桌面名称和 Agent 文案统一改为“邮箱总管”，包名及更新接口保持兼容。

0.8.5 版在安卓通知和网页推送中显示收件邮箱地址，同时保留邮件主题和总结，方便区分多个邮箱。

0.9.0 版提供“清爽工作台”和“深色指挥台”两套界面。网页在智能设置中选择主题，并保存在当前浏览器；安卓在设置的“界面主题”中选择，并保存在当前手机。提醒、验证码、聊天、用量和表单跟随主题切换。网页采用响应式侧栏或顶部导航；旧账号、App 包名和 OTA 更新路径保持兼容。

0.9.1 版在网页和安卓提醒页增加“全部已阅”。操作会把当前用户的全部未阅提醒标为已阅；安卓同时清除对应通知。此操作只改变邮箱总管的提醒状态，不会修改原邮箱邮件的已读状态。

0.3.0 版重新设计安卓界面：首页集中显示提醒、Agent 总结和原邮箱入口；设置页管理 QQ 邮箱、DeepSeek、通知与应用更新。Gmail 和 Outlook 暂未启用。

发布下一版时，先增加 android/app/build.gradle 的 versionCode 和 versionName，使用同一签名密钥构建并上传 APK，最后更新 web/update.json 中的版本和 APK SHA-256。调试签名依赖构建机的 ~/.android/debug.keystore；换构建机或正式发布时必须妥善管理签名密钥，否则无法覆盖安装旧版。

重新构建：

    cd android
    gradle assembleDebug

需要 JDK 17、Android SDK Platform 34、Android Gradle Plugin 8.2。未安装全局 gradle 时可用 Gradle Wrapper 或 Android Studio 构建。

## 运行边界

关闭正文总结时，智能体只根据邮件标题等头部信息筛选。开启后会分析有限长度的正文片段；长邮件的总结可能不完整。智能体不发送、删除或标记原邮件，也不访问附件。IMAP 账号需要在各自邮箱后台启用该服务。网站目前采用单进程调度器；如扩展到大量用户，应将调度任务迁到独立队列并改用 PostgreSQL。安卓后台检查为系统允许的近似周期，无法保证精确到分钟。

## 忘记登录密码

登录页选择「忘记密码」，输入注册邮箱，从原邮箱复制重置码，设置 12 到 128 位新密码。重置码 10 分钟内有效，只能使用一次。有效期内不会重复发送，投递失败也要等到期再试。成功后所有设备需要重新登录并重新订阅推送，未完成的邮箱授权需要重新开始。已绑定的邮箱、提醒和 API 密钥保留。

要启用邮件自助重置，在服务端 .env 中配置 RESET_SMTP_HOST、RESET_SMTP_USER（完整发信邮箱）和 RESET_SMTP_PASSWORD（SMTP 授权码），然后重启服务。使用独立的服务邮箱和 465 端口隐式 TLS。例如 QQ 邮箱使用 smtp.qq.com。请先确认现有账号的注册邮箱确实由对应用户控制，现有注册流程未验证邮箱归属。不要将 .env 提交到仓库。

未配置 SMTP 时，管理员核实用户身份后可在运行实例所在目录生成一次性重置码。确认使用与运行服务相同的 DB_PATH 和 SESSION_SECRET。以下两条命令按部署方式选择一条，把 user@example.com 换成注册邮箱。

```sh
cargo run --release --locked -- reset-code user@example.com
docker compose exec app mail-sentinel reset-code user@example.com
```

新码会立即替换旧码。请在私密终端执行，直接在「忘记密码」页填写邮箱、重置码和新密码，无需点击发送。不要把重置码贴进聊天或日志。
