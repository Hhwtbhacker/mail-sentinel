# Mail Sentinel 项目结构阅读指南

第一次读代码，建议先追踪「打开首页后，提醒列表从哪里来」，再追踪「新邮件如何变成提醒」。前一条路径由浏览器发起，后一条由服务端独立执行。两者通过 SQLite 的 `reminders` 表衔接。

## 1. 先看入口

| 想了解什么 | 从哪里开始 | 重点看什么 |
| --- | --- | --- |
| 服务如何启动 | [src/main.rs](../src/main.rs) | `main` 加载配置、打开数据库、启动调度器和 HTTP 服务。传入 `init` 时只执行初始化 |
| 浏览器加载什么 | [web/index.html](../web/index.html) → [frontend/app.ts](../frontend/app.ts) | 对照页面元素的 ID 找事件绑定，从文件末尾的 `boot()` 开始 |
| 接口如何分发 | [src/main.rs](../src/main.rs) → [src/api.rs](../src/api.rs) | `router` 注册路径，`dispatch` 拆分请求，`handle` 按 HTTP 方法和路径片段匹配 |
| 数据如何保存 | [src/schema.sql](../src/schema.sql) → [src/database.rs](../src/database.rs) | 表、唯一约束和索引，连接池、初始化和旧库升级 |
| 谁在检查邮箱 | [src/mail.rs](../src/mail.rs) | 按 `schedule → check → receive → record` 阅读 |

同一个 Axum 服务提供首页 `/`、静态资源 `/assets`、健康检查 `/health` 和业务接口 `/api/*`。Android 客户端也调用这些业务接口，修改响应字段时请一并检查 [Api.java](../android/app/src/main/java/com/mailsentinel/app/Api.java)。

## 2. 跟一次首页刷新

1. [app.ts](../frontend/app.ts) 的 `boot()` 请求 `GET /api/me`。请求失败会显示登录页，因此遇到意外退出时，先在浏览器网络面板查看这次请求的状态码。
2. 登录后，[dashboard.ts](../frontend/dashboard.ts) 的 `refresh()` 并行请求邮箱和提醒。新版网页不再请求独立的用量接口。页面每 5 秒刷新一次。手动触发收信走单独的接口。
3. 在 [api.ts](../frontend/api.ts) 搜索 `/api/reminders`，查看返回类型 `Reminder[]` 和底部的请求实现。
4. 在 [main.rs](../src/main.rs) 看 `dispatch`。它用 `spawn_blocking` 执行同步逻辑。登录、注册、OAuth 回调和退出单独处理。普通业务请求经 [account.rs](../src/account.rs) 验证会话后，带着用户 ID 进入 `api::handle`。
5. 在 [api.rs](../src/api.rs) 搜索 `("GET", ["reminders"])`。查询按当前用户筛选，关联邮箱和用量，按创建时间倒序返回最近 100 条。回到 `dashboard.ts` 搜索 `items.forEach`，查看每条提醒如何渲染。

**动手练习**　从 `dashboard.ts` 的 `done.onclick` 跟到 `POST /api/reminders/{id}/read`，看 SQL 如何同时限定提醒 ID 和用户 ID。再对照 `app.ts` 的 `#markAllRead`。全部已读会更新该用户的所有未读提醒，范围可以超过页面展示的 100 条。

## 3. 跟一封新邮件

```mermaid
flowchart TD
    S["定时扫描到期邮箱"] --> C["mail::check"]
    M["手动检查接口"] --> C
    C --> R["receive 通过 IMAP 收信"]
    R --> P["record 解析邮件并提取验证码"]
    P --> T["事务写入 processed_messages 和 reminders"]
    T --> Q["首页下次刷新可读到提醒"]
    T -->|新增且已配置推送密钥| N["push::notify"]
    T -->|新增、无验证码且用户有 API 密钥| A["agent::enrich"]
    A --> U["更新提醒摘要和优先级"]
```

- **调度**　[mail.rs](../src/mail.rs) 的 `schedule` 每 5 秒查一次到期邮箱，每批最多 20 个。`RUNNING` 防止进程内重复检查同一邮箱。即使关闭网页，后台仍会运行。
- **手动检查**　[api.rs](../src/api.rs) 会检查邮箱归属。距上次检查不足 60 秒时返回 429。收信失败时，`check` 会把错误写入 `mailboxes.last_error`，排查时也要查看这个字段。
- **提醒和摘要**　`record` 提交事务、归还连接后才启动后续任务。用户可能先看到初始提醒，再看到 AI 更新。推送使用初始内容，已识别的验证码邮件跳过 AI 分析。

## 4. 按功能定位修改点

| 功能 | 代码入口 | 相关数据 |
| --- | --- | --- |
| 注册、登录、会话 | [account.rs](../src/account.rs) | `users`、`sessions` |
| Google 和 Microsoft 邮箱授权 | [app.ts](../frontend/app.ts) 的 `oauth` → [oauth.rs](../src/oauth.rs) 的 `start` 和 `callback` | `oauth_states`、`mailboxes` |
| 聊天、草稿、邮件分析 | [agent.rs](../src/agent.rs) 的 `chat`、`draft`、`enrich`，对应 [chat.txt](../src/chat.txt)、[draft.txt](../src/draft.txt)、[triage.txt](../src/triage.txt) | `chat_messages`、`draft_usage`、`token_usage` |
| 确认发信 | [compose.ts](../frontend/compose.ts) 的 `#draftSend` → [api.rs](../src/api.rs) → [mail.rs](../src/mail.rs) 的 `send` 和 `smtp` | `outbound_mail`，重点检查重复提交 |
| Web 推送 | [app.ts](../frontend/app.ts) 注册订阅 → [push.rs](../src/push.rs) 保存和发送 → [sw.ts](../frontend/worker/sw.ts) 接收 | `push_subscriptions` |
| 页面布局、主题和交互 | [index.html](../web/index.html)、[style.css](../web/style.css)、[theme.css](../web/theme.css)、[ui.ts](../frontend/ui.ts) | 页面元素 ID 和控件类型 |

## 5. 修改代码时容易漏掉的地方

**前端构建顺序**　[tsconfig.json](../frontend/tsconfig.json) 按 `api.ts → ui.ts → dashboard.ts → compose.ts → app.ts` 的顺序合并脚本，共享全局作用域。新增页面脚本要加入 `files`，并留意初始化顺序。Service Worker 使用[独立配置](../frontend/worker/tsconfig.json)。修改 TS 后重新构建 `web/app.js` 和 `web/sw.js`，直接修改这两个文件会在下次构建时丢失。

**数据库连接的寿命**　HTTP 请求和收信任务共享同一个 r2d2 池。`db.clone()` 共享池，`db.get()?` 借出连接，离开作用域或显式 `drop` 后归还。`DB_POOL_SIZE` 默认 4，允许 1 到 32。等待空闲连接和 SQLite 等待锁分别设置了 5 秒超时。新增网络调用时，参考手动检查分支的 `drop(lease)`，先归还连接再等待外部服务。

**新增提醒字段**　依次检查 `schema.sql` 建表、`database.rs::initialize` 旧库升级、`mail.rs` 写入、`api.rs` 查询、`api.ts` 类型和 `dashboard.ts` 渲染。仅修改建表语句无法给已有表补列。

## 6. 如何验证

在仓库根目录执行以下命令。首次安装前端依赖时执行 `npm ci`。

```sh
npm ci
npm run typecheck
npm run build
cargo test --locked
```

[src/tests.rs](../src/tests.rs) 覆盖接口流程，部分模块内部还有单元测试。浏览器测试需要 Chromium，设置实际路径后单独执行。

```sh
CHROMIUM_PATH=/path/to/chromium cargo test --locked browser -- --ignored
```

[tests/browser.mjs](../tests/browser.mjs) 用于检查页面交互。测试模式下 `mail::check` 使用样例邮件，真实邮箱的授权与投递需要另行验证。运行配置、Docker 和 systemd 部署见 [README](../README.md)。`scripts/` 下的 Python 文件用于辅助诊断和维护，日常启动无需运行它们。
