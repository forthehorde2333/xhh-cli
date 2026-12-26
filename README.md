# xhh-cli

不止搜索的小黑盒全能 CLI！Rust 原生单文件 exe，hkey 签名直连：搜帖读正文、看评论、查游戏库与玩家评测、扫码登录、点赞投币、Markdown 图文发帖一键上传图床。内置 MCP Server 与 Agent 技能包，让 Claude / Cursor 等 AI 助手直接读懂盒友心声，并自带安全预览闸与风控冷却保护。

## 它是什么

小黑盒的接口需要 `hkey` 签名，写接口还需要登录态和风控 cookie。这个工具把签名与登录流程用 Rust 实现，直接请求接口：搜索与评论落盘为 JSON 和 Markdown，写操作默认先干跑预览、显式确认才实发。

- 匿名可用：不登录就能搜帖子、游戏、用户和综合结果，也能看评论树。
- 写操作安全闸：不带 `--yes` 只打印预览，不发任何写请求；带 `--yes` 才真正提交。
- 单文件：一个 `xhh-cli.exe`，不下载浏览器；仅在补风控 cookie 时按需调用本机已有的 Edge / Chrome headless。
- 落盘：每次搜索/评论调用都在结果目录（默认 `D:\Atlas\output\xhh-cli`，可用环境变量 `XHH_OUTPUT_DIR` 修改；无 D 盘时回退到 `XHH_HOME` 目录本身（无 `/output` 子目录））下新建目录，登录 Cookie 仍保存在 `XHH_HOME`，保存 `results.json` / `list.md`（或 `comments.json`）。
- 正文与游戏信息一站查清：`read` 读取帖子完整正文，`search --with-comments` 跨帖汇总热门评论，`games` / `review` / `game-detail` 查游戏库与评测。
- Markdown 富文本发帖：`md-render` 本地预览，`post --md-file` 内嵌本地图片在 `--yes` 时自动上传图床并替换 URL。
- 内置 MCP Server（`xhh-cli mcp`）：专注只读查询（8 个只读工具 + 风控熔断）；写操作统一走 CLI dry-run 预览 + `--yes` 实发安全闸。
- 风控安全防线：新增退出码 `5`（验证码风控）与 `6`（频率限制/写冷却保护）区分，跨进程写冷却与请求间隔保护，遇到风控绝不硬闯。

## 安装

两种方式任选其一：

1. **下载预编译的 `xhh-cli.exe`**（[Releases](https://github.com/forthehorde2333/xhh-cli/releases) 页）：放到任意目录并加入 `PATH`（Windows 示例：`setx PATH "%PATH%;<安装目录>"` 后重开终端，或在系统环境变量界面添加）。安装后运行 `xhh-cli --selftest` 自检签名算法（离线），`xhh-cli check` 查看 `XHH_HOME`。
2. **从源码构建**（需要 Rust 工具链 stable）：

```bash
cargo build --release
# 产物: target/release/xhh-cli.exe
```

把 `xhh-cli.exe` 放到 PATH 里，或者直接用它所在的路径调用。

## 用法

```
xhh-cli search <关键词> [--type link|game|user|general] [--limit N] [--offset N] [--sort-filter S] [--time-range S] [--json]
xhh-cli comments <link_id> [--page N] [--limit N] [--sort hot|new] [--json]
xhh-cli check
xhh-cli --selftest

# 登录与凭据
xhh-cli login qr [--timeout 秒] [--json]
xhh-cli login send <手机号> [--json]
xhh-cli login verify <手机号> <验证码> [--json]
xhh-cli login sms [--json]
xhh-cli login 2fa <验证码> [--json]
xhh-cli login token [--json]
xhh-cli login status [--json]
xhh-cli login import-cookie [--stdin | cookie串] [--json]
xhh-cli logout [--all] [--json]

# 互动写操作（不加 --yes 只预览）
xhh-cli comment <link_id> --text <内容> [--reply 评论ID] [--root 根评论ID] [--img URL]... [--yes] [--json]
xhh-cli like <link_id> [--undo] [--yes] [--json]
xhh-cli fav <link_id> [--undo] [--folder 收藏夹ID] [--yes] [--json]
xhh-cli like-comment <comment_id> [--link <link_id>] [--yes] [--json]
xhh-cli upload <图片路径>... [--yes] [--json]
xhh-cli limits [--json]
xhh-cli post --title <标题> --text <正文> [--topic ID]... [--img 本地图]... [--yes] [--json]
xhh-cli vote <link_id> --options id1,id2 [--yes] [--json]
xhh-cli coin <link_id> [--undo] [--yes] [--json]
```

### 上传、发帖、投票与投币

- `limits`：**只读**命令（不需要 `--yes`，但需先登录），查询当前账号的发帖/评论限制。
- `upload <图片>...`：把本地图片（png/jpg/jpeg/gif/webp）上传到小黑盒图床并打印可公开访问的 URL（可用于 `comment --img`）。**注意：上传后的图片保留在账号图床，平台无公开删除图片接口。**
- `post`：发布图文帖。先不带 `--yes` 预览（不会上传图片也不发请求），加 `--yes` 后流程为：查询 `limits` → 依次上传 `--img` 本地图 → 提交富文本块到 `link/post`。`--topic` 可多次传入或逗号分隔。
- `vote` / `coin`：给投票帖投选项（`--options` 逗号分隔选项 ID）/ 给帖子投币（`--undo` 取消投币）。
- **安全闸**：除只读的 `limits` 外，以上命令未传 `--yes` 时一律只输出预览并退出（退出码 0），零写请求。写请求绝不自动重试。

示例：

```bash
xhh-cli search "艾尔登法环" --type link --limit 5
xhh-cli search "艾尔登法环" --type game --limit 5
xhh-cli comments 198769120 --limit 5
xhh-cli search "艾尔登法环" --type link --limit 5 --json
```

`--type` 默认 `link`（帖子），`--limit` 默认 20，`--offset` 默认 0；`--sort-filter` / `--time-range` 默认空串（由接口默认排序/不限时间）。
`comments` 的 `--page` 默认 1，`--limit` 默认 20，`--sort` 默认 `hot`。

### 环境变量

| 变量 | 作用 | 默认 |
|---|---|---|
| `XHH_HOME` | 登录凭据根目录（显式设置时结果也默认落在这里） | `~/.xhh-cli` |
| `XHH_OUTPUT_DIR` | 搜索结果/评论/正文落盘目录（优先级最高） | 普通场景默认 `D:\Atlas\output\xhh-cli`（无 D 盘时存 `XHH_HOME`） |
| `XHH_BROWSER_PATH` | `login token` 指定的 Chrome/Edge 可执行文件路径 | 自动查找本机 Chrome/Edge |

### 登录与双 cookie

小黑盒区分两类 cookie：

- **登录态 `user_pkey`**：扫码或短信登录后获得，代表「你是谁」。写接口（评论、点赞、收藏）必须带它。
- **风控 cookie `x_xhh_tokenid`**：平台页面风控脚本下发。登录流程不一定给，写接口缺它时会返回 `status=show_captcha`，本工具以退出码 **5** 报告。

推荐用法：

1. `xhh-cli login qr`：终端打印二维码与链接，用手机小黑盒 App 扫码确认即可（二维码超时或失效退出码 4；遇到账号两步验证按提示运行 `login 2fa <6位验证码>`）。
2. 短信登录：`login send 13800138000` 发码、`login verify 13800138000 123456` 完成登录；或运行 `login sms` 交互式输入（验证码不回显）。手机号先经内置公钥 RSA 加密再发送，不会在参数或 body 里明文暴露给 cookie 文件之外的日志。
3. 遇到退出码 5（风控）：运行 `xhh-cli login token`。它会用本机 Edge/Chrome headless 开一个临时匿名配置目录访问社区页，取回 `x_xhh_tokenid` 合并进本地 cookie（**不会覆盖你的登录 `user_pkey`**），临时目录自动清理。
4. 也可以从已登录的浏览器手动复制 cookie 串，用 `xhh-cli login import-cookie --stdin`（从标准输入粘贴）导入。

凭据保存在 `$XHH_HOME/bin/cookies.json`。请不要分享该文件，也不要把它提交进任何 git 仓库。`login status` 只显示昵称与布尔状态，绝不打印 pkey/token 原值。`logout` 只清本机保存的登录 cookie（保留风控 cookie），`logout --all` 连同风控 cookie 和待验证状态一起清空。

### 写操作安全闸

- **不加 `--yes` 永远是预览**：`comment` / `like` / `fav` / `like-comment` 不带 `--yes` 时，只输出动作、目标 ID 和表单参数（`--json` 时含 `"dry_run":true`），退出码为 0，不发出任何 HTTP 请求；即使未登录也能预览。
- **`--yes` 才实发**：实发前检查本地是否有 `user_pkey`，没有则提示登录并以退出码 1 结束。
- **写请求绝不自动重试**：网络超时也只发 1 次，避免重复评论。
- **参数说明**：
  - `comment`：`--reply` 是被回复评论 ID、`--root` 是楼中楼根评论 ID，顶层评论都不用传（默认 `-1`），楼中楼回复建议两个一起传。`--img` 可多次传入，自动用 `;` 连接。
  - `like` / `fav`：加 `--undo` 分别取消点赞、取消收藏。
  - `like-comment`：只支持给评论点赞，上游接口无取消功能，传 `--undo` 会报参数错误（退出码 2）。

### 退出码

| 码 | 含义 |
|---|---|
| 0 | 成功（含 dry-run 预览成功） |
| 1 | 业务失败 / 网络或落盘失败 / 未登录执行需登录操作 |
| 2 | 命令行参数错误；本地图片预检失败（扩展名/魔数/空文件/超过 20MB 等） |
| 4 | 搜索无结果，或扫码超时、被取消、二维码失效 |
| 5 | 触发验证码风控（`show_captcha`）：请先运行 `xhh-cli login token` 或到网页手动过滑块，冷却 3–10 分钟后再试 |
| 6 | 触发频率限制（HTTP 429 / 频控文案）或触发工具内跨进程写冷却保护：冷却 3–10 分钟后再试，**切勿自动重试** |

## 输出结构

搜索（`search`）：

```
$XHH_HOME/<type>-<关键词>-<YYYYMMDD-HHMMSS>/
  results.json   # 结构化结果
  list.md        # 人类可读清单
```

评论（`comments`）：

```
$XHH_HOME/comments-<link_id>-<YYYYMMDD-HHMMSS>/
  comments.json  # 评论树（含楼中楼）
```

`results.json` 顶层字段：`query`、`type`、`total`、`items`（帖子）、`games`（游戏）、`users`（用户）。`total` 是本次响应解析出的条数（接口不返回全局总数，分页请用 `--offset`）。
`comments.json` 顶层字段：`link_id`、`title`、`total_floor_num`、`total_page`、`comments`（每项含 `sub_comments`）、`errors`（无法解析的评论项，不影响其余项）。

## 扩展命令（A/B/C/D）与风控保护

### 只读查询（无需 `--yes`，部分需登录）
- **`read <link_id或帖子URL> [--with-comments] [--comment-top N]`**：读取帖子正文与图片/视频列表（走 `/bbs/app/link/tree`，支持 ID 或分享 URL），输出标题、作者、userid、正文、图片、视频、点赞/评论/阅读量、分享链接等字段并自动落盘到结果目录（默认 `D:\Atlas\output\xhh-cli`）下 `read-<link_id>-<时间戳>/post.json`（时间戳精确到毫秒，同毫秒重复调用自动追加 `-1`、`-2` 后缀，不会覆盖已有结果；搜索与评论落盘同样如此）；加 `--with-comments` 会附带热门评论（结构与 `comments --json` 一致：`{id,author,content,create_at,sub_comments}`），首次 link/tree 响应自带评论时直接复用不二次请求；若拉取评论遇退出码 5/6，正文仍会落盘 `post.json` 并输出 `partial:true` + 对应退出码结束。
- **`search "<关键词>" --with-comments [--comment-top N]`**：搜完帖子自动串行拉取每条帖子的热门评论摘要；登录态最多拉前 5 帖，匿名态最多 3 帖并打印风控警告。拉取间隔遵循节流器，非风控失败写入该帖的 `comments_error` 继续；**一旦遇到退出码 5（验证码）或 6（限频）立即停止**，已抓到的部分结果在 `--json` 下带 `partial: true` 输出并退出 5/6。
- **`games [--offset N] [--limit N]`**：读取**本人登录账号**游戏库（需已登录含 `user_pkey`，未登录退出码 1 且不发网络请求）。
- **`review <appid>`**（或 `review --game <appid>`）：读取指定游戏的玩家评测列表（只读，无需 `--yes`）。
- **`game-detail <appid>`**：查询游戏详情。

### Markdown 富文本发帖（默认仍是纯文本发帖）
- **`md-render --file a.md [--json]`**：纯本地把 Markdown 渲染成 HTML 和图片清单，**零网络、不登录、不上传图片**，用于发帖前预览效果。
- **`post --title "标题" --text "正文" [--markdown] [--img ...]` 或 `post --title "标题" --md-file a.md [--img ...]`**：
  - `--md-file a.md` 从 Markdown 文件读正文；`--markdown` 是布尔开关，表示把 `--text` 的内容按 Markdown 解析（如 `post --title "T" --text "含 ![a](x.png) 的正文" --markdown`）。**`--text`（未加 `--markdown`）与 `--md-file` 二选一，同时给或都不给退出码 2**。本地图片统一校验扩展名（jpg/jpeg/png/gif/webp）、魔数与 ≤20MB 大小，所有写命令预览即执行本地图片校验。不加 `--markdown`/`--md-file` 时原纯文本 `post` 行为 100% 不变。
  - 本地 Markdown 图片（相对路径/绝对路径）在 **加 `--yes` 实发时**自动上传小黑盒图床并替换为图床 URL；代码块（``` 围栏）内的 `![...](...)` **不会**被误识别为图片。
  - 外链图片（`http(s)://...`）默认保留原 URL 嵌入；加 `--rehost-external`（仅实发时生效）才会转存到小黑盒图床。
  - 仅支持受限 Markdown（标题、段落、粗体/斜体、链接、图片、列表、引用、代码块、分割线），内联 HTML 会被转义防注入。

### MCP stdio Server（接入 Claude/Cursor 等客户端）
- 启动命令：`xhh-cli mcp`（默认只暴露 **8 个只读工具**：`search`、`comments`、`read`、`games`、`review`、`game_detail`、`login_status`、`md_render`）。
- `--allow-write` 为**向后兼容保留参数（no-op）**：老配置可正常启动，但 MCP 不再暴露任何写工具。需要写预览时请在终端运行 `xhh-cli <写命令>`（不加 `--yes`，可加 `--json` 获取结构化预览），确认后再加 `--yes` 实发。
- `--read-only` 强制只读（兼容保留）。协议为换行分隔 JSON-RPC 2.0，EOF（stdin 关闭）时退出码 0。

### 风控与频率保护规则（全局生效）
- **GET 重试收紧**：仅网络超时（连接拒绝、服务端断连等非超时网络错误不重试）或 HTTP 502/503/504 自动重试 1 次（间隔 800ms + 重新节流）；HTTP 429、4xx、500 普通错误一律**不重试**；任何 `show_captcha` 一律立即返回退出码 5。
- **进程内节流**：真实外发请求默认最小间隔 400ms，搜索和 `/bbs/app/link/tree` 最小间隔 1000ms（本地 `127.0.0.1` 测试端点自动豁免）。
- **跨进程写冷却**：写评论/点赞/收藏/投票/投币默认**最小间隔 8 秒**，发帖 `link/post` **最小间隔 60 秒**（独立计时）。冷却截止时间记录在 `$XHH_HOME/bin/.rate-state.json`（**只存时间戳，不含 cookie/个人信息**；这是本地防误触保护、不是安全边界，删除或改短该文件会绕过工具内冷却，风控仍由服务端约束）。冷却期内加 `--yes` 实发会被本地拦截并返回**退出码 6**（**0 网络请求发出**）；**不加 `--yes` 的预览不受冷却限制**。可用 `XHH_WRITE_INTERVAL_SECS` 调整间隔（合法范围 2–86400 秒，超出自动截断）。
- **MCP 熔断**：MCP 进程内一旦遇到 `show_captcha` 或 429，首次触发冷却 3 分钟；距上次触发 15 分钟内再次触发冷却 10 分钟（超过 15 分钟恢复正常计数）。熔断期除 `md_render`/`login_status` 外的工具直接报错并提示冷却剩余时间，**不向服务器发出任何网络请求**。
- **处置 SOP**：遇到退出码 5 或 6 → **停止一切自动重试** → 冷却 3–10 分钟 → 必要时运行 `xhh-cli login token` 或网页过滑块 → 先跑 `login status` 确认正常。

## 已知边界

- **匿名可用**：搜索和评论不需要登录；帖子完整正文可用 `xhh-cli read <link_id>` 获取（公开帖匿名可读）。
- **帖子详情接口**：网页版 `/bbs/web/link/detail` 返回「请使用 APP 查看」，正文读取请用 `read`（走 `link/tree`）。
- **视频**：`read` 会输出帖子附带的视频信息字段，不下载/转码视频流。
- **搜索无结果**：接口可能对无意义词返回模糊匹配结果，此时按有结果处理；真正 0 条时退出码为 4。
- **字段容错**：接口返回的 `hashtags` 可能是字符串数组或对象数组，`price` 可能是字符串或对象，解析层都做了兼容。
- **公共参数**：请求里的 `heybox_id=36331242`、`imei=58dcf9f48bba35a0` 是从公开参考实现抄来的固定占位值，不是任何人的账号信息。
- **User 类型**：`--type user` 返回用户列表（`users[]`：userid / username / avatar / follower_count）。
- **终端显示上限**：终端清单最多打印前 20 条（超出会提示「其余 N 条见 results.json / comments.json」）；`--json` 与落盘文件始终是完整数据。
- **网络错误**：超时会提示「网络请求超时，请重试」；其他网络失败也会附「请重试」。

## 与 xhs-search 的关系

同为「签名直连 + 落盘交付」的形态，但小黑盒是游戏社区（帖子/游戏库/用户），签名只有一套 `hkey`（md5 + 线性变换），不需要 JS 引擎。

## 免责声明

本项目是个人学习与技术研究工具，通过非官方接口访问小黑盒。此类模拟客户端签名与自动化调用方式不符合平台用户协议中关于第三方脚本/工具访问平台的相关约定，存在触发平台风控、验证码拦截、限流、功能限制甚至账号封禁的风险，使用者须自行承担全部后果。

仅限本人账号个人低频自用。严禁用于批量营销铺量、刷量控评、站外导流、多账号矩阵或商业代发代评。写操作（评论、点赞、收藏、发帖等）会对你的真实账号产生公开影响，请务必先预览确认再加 `--yes` 执行；接口字段与签名算法可能随平台调整而失效。

## License

MIT