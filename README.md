# xhh-search

小黑盒（xiaoheihe）社区工具，Rust 编写，单文件 exe：匿名搜索与评论读取开箱即用，登录后支持发评论、点赞收藏、图片上传、发帖、投票与投币。

## 它是什么

小黑盒的接口需要 `hkey` 签名，写接口还需要登录态和风控 cookie。这个工具把签名与登录流程用 Rust 实现，直接请求接口：搜索与评论落盘为 JSON 和 Markdown，写操作默认先干跑预览、显式确认才实发。

- 匿名可用：不登录就能搜帖子、游戏、用户和综合结果，也能看评论树。
- 写操作安全闸：不带 `--yes` 只打印预览，不发任何写请求；带 `--yes` 才真正提交。
- 单文件：一个 `xhh-search.exe`，不下载浏览器；仅在补风控 cookie 时按需调用本机已有的 Edge / Chrome headless。
- 落盘：每次搜索/评论调用都在 `XHH_HOME` 下新建一个目录，保存 `results.json` / `list.md`（或 `comments.json`）。

## 安装

两种方式任选其一：

1. **下载预编译的 `xhh-search.exe`**（[Releases](https://github.com/forthehorde2333/xiaoheihe-search/releases) 页）：放到任意目录并加入 `PATH`（Windows 示例：`setx PATH "%PATH%;<安装目录>"` 后重开终端，或在系统环境变量界面添加）。安装后运行 `xhh-search --selftest` 自检签名算法（离线），`xhh-search check` 查看 `XHH_HOME`。
2. **从源码构建**（需要 Rust 工具链 stable）：

```bash
cargo build --release
# 产物: target/release/xhh-search.exe
```

把 `xhh-search.exe` 放到 PATH 里，或者直接用它所在的路径调用。

## 用法

```
xhh-search search <关键词> [--type link|game|user|general] [--limit N] [--offset N] [--sort-filter S] [--time-range S] [--json]
xhh-search comments <link_id> [--page N] [--limit N] [--sort hot|new] [--json]
xhh-search check
xhh-search --selftest

# 登录与凭据
xhh-search login qr [--timeout 秒] [--json]
xhh-search login send <手机号> [--json]
xhh-search login verify <手机号> <验证码> [--json]
xhh-search login sms [--json]
xhh-search login 2fa <验证码> [--json]
xhh-search login token [--json]
xhh-search login status [--json]
xhh-search login import-cookie [--stdin | cookie串] [--json]
xhh-search logout [--all] [--json]

# 互动写操作（不加 --yes 只预览）
xhh-search comment <link_id> --text <内容> [--reply 评论ID] [--root 根评论ID] [--img URL]... [--yes] [--json]
xhh-search like <link_id> [--undo] [--yes] [--json]
xhh-search fav <link_id> [--undo] [--folder 收藏夹ID] [--yes] [--json]
xhh-search like-comment <comment_id> [--link <link_id>] [--yes] [--json]
xhh-search upload <图片路径>... [--yes] [--json]
xhh-search limits [--json]
xhh-search post --title <标题> --text <正文> [--topic ID]... [--img 本地图]... [--link-tag 27] [--yes] [--json]
xhh-search vote <link_id> --options id1,id2 [--yes] [--json]
xhh-search coin <link_id> [--undo] [--yes] [--json]
```

### 上传、发帖、投票与投币

- `limits`：**只读**命令（不需要 `--yes`，但需先登录），查询当前账号的发帖/评论限制。
- `upload <图片>...`：把本地图片（png/jpg/jpeg/gif/webp）上传到小黑盒图床并打印可公开访问的 URL（可用于 `comment --img`）。**注意：上传后的图片保留在账号图床，平台无公开删除图片接口。**
- `post`：发布图文帖。先不带 `--yes` 预览（不会上传图片也不发请求），加 `--yes` 后流程为：查询 `limits` → 依次上传 `--img` 本地图 → 提交富文本块到 `link/post`。`--topic` 可多次传入或逗号分隔。
- `vote` / `coin`：给投票帖投选项（`--options` 逗号分隔选项 ID）/ 给帖子投币（`--undo` 取消投币）。
- **安全闸**：除只读的 `limits` 外，以上命令未传 `--yes` 时一律只输出预览并退出（退出码 0），零写请求。写请求绝不自动重试。

示例：

```bash
xhh-search search "艾尔登法环" --type link --limit 5
xhh-search search "艾尔登法环" --type game --limit 5
xhh-search comments 198769120 --limit 5
xhh-search search "艾尔登法环" --type link --limit 5 --json
```

`--type` 默认 `link`（帖子），`--limit` 默认 20，`--offset` 默认 0；`--sort-filter` / `--time-range` 默认空串（由接口默认排序/不限时间）。
`comments` 的 `--page` 默认 1，`--limit` 默认 20，`--sort` 默认 `hot`。

### 环境变量

| 变量 | 作用 | 默认 |
|---|---|---|
| `XHH_HOME` | 落盘与凭据根目录 | `~/.xiaoheihe-search` |
| `XHH_BROWSER_PATH` | `login token` 指定的 Chrome/Edge 可执行文件路径 | 自动查找本机 Chrome/Edge |

### 登录与双 cookie

小黑盒区分两类 cookie：

- **登录态 `user_pkey`**：扫码或短信登录后获得，代表「你是谁」。写接口（评论、点赞、收藏）必须带它。
- **风控 cookie `x_xhh_tokenid`**：平台页面风控脚本下发。登录流程不一定给，写接口缺它时会返回 `status=show_captcha`，本工具以退出码 **5** 报告。

推荐用法：

1. `xhh-search login qr`：终端打印二维码与链接，用手机小黑盒 App 扫码确认即可（二维码超时或失效退出码 4；遇到账号两步验证按提示运行 `login 2fa <6位验证码>`）。
2. 短信登录：`login send 13800138000` 发码、`login verify 13800138000 123456` 完成登录；或运行 `login sms` 交互式输入（验证码不回显）。手机号先经内置公钥 RSA 加密再发送，不会在参数或 body 里明文暴露给 cookie 文件之外的日志。
3. 遇到退出码 5（风控）：运行 `xhh-search login token`。它会用本机 Edge/Chrome headless 开一个临时匿名配置目录访问社区页，取回 `x_xhh_tokenid` 合并进本地 cookie（**不会覆盖你的登录 `user_pkey`**），临时目录自动清理。
4. 也可以从已登录的浏览器手动复制 cookie 串，用 `xhh-search login import-cookie --stdin`（从标准输入粘贴）导入。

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
| 2 | 命令行参数错误 |
| 4 | 搜索无结果，或扫码超时、被取消、二维码失效 |
| 5 | 触发验证码风控（`show_captcha`）：请先运行 `xhh-search login token` 或重新登录 |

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

## 已知边界

- **匿名可用**：搜索和评论不需要登录；帖子完整正文接口 `/bbs/app/api/share/data` 需要 `x_xhh_tokenid`（登录态），本工具不覆盖。
- **详情不覆盖**：`/bbs/web/link/detail` 返回「请使用 APP 查看」，本工具只取搜索结果里的标题/摘要/作者/图片列表。
- **视频不覆盖**：只处理图文帖和评论，不解析视频内容。
- **搜索无结果**：接口可能对无意义词返回模糊匹配结果，此时按有结果处理；真正 0 条时退出码为 4。
- **字段容错**：接口返回的 `hashtags` 可能是字符串数组或对象数组，`price` 可能是字符串或对象，解析层都做了兼容。
- **公共参数**：请求里的 `heybox_id=36331242`、`imei=58dcf9f48bba35a0` 是从公开参考实现抄来的固定占位值，不是任何人的账号信息。
- **User 类型**：`--type user` 返回用户列表（`users[]`：userid / username / avatar / follower_count）。
- **终端显示上限**：终端清单最多打印前 20 条（超出会提示「其余 N 条见 results.json / comments.json」）；`--json` 与落盘文件始终是完整数据。
- **网络错误**：超时会提示「网络请求超时，请重试」；其他网络失败也会附「请重试」。

## 与 xhs-search 的关系

同为「签名直连 + 落盘交付」的形态，但小黑盒是游戏社区（帖子/游戏库/用户），签名只有一套 `hkey`（md5 + 线性变换），不需要 JS 引擎。

## 免责声明

本项目仅用于个人学习、信息检索与本人账号的授权操作。请遵守小黑盒的用户协议与社区规范，控制评论/点赞频率，不要刷屏、骚扰他人或用于商业批量操作。写操作会对你的真实账号产生公开影响，请自行确认预览内容并承担相应账号风险。接口字段和签名算法可能随平台更新而变化，不保证长期可用。 写操作请控制频率，遵守小黑盒社区规范；账号触发验证码或封禁风险由使用者自行承担。


## License

MIT