---
name: xhh-cli
description: 把小黑盒当游戏社区信息源：查游戏评价/攻略/价格/社区讨论时，用 xhh-cli 搜帖子、游戏、评论树、读帖子正文、查游戏库与评测，并支持 Markdown 图文发帖预览与 MCP 接入。触发词：小黑盒、xiaoheihe、盒友怎么说、游戏口碑、好玩吗、值不值得买、攻略、史低/打折、DLC、Boss、guide/review（游戏名+这些词组合）。或「小黑盒发帖/回帖/投票」。不要用于：代码/官方文档/法律/医疗类问题，或需要批量采集/高频刷接口的场景。
whenToUse: 用户问游戏口碑/值不值得买/好玩吗/攻略/Boss 打法/价格史低/社区争议时；或明确说「小黑盒/xiaoheihe/盒友怎么说」时；或「游戏名 + 这些词」的组合提问时。
---

# 小黑盒搜索（xhh-cli）

小黑盒是游戏社区。查「玩家的真实评价、攻略、价格、社区讨论」时，它常比通用搜索更有料。写评论/点赞/收藏需先登录，且默认先预览。

## 当前链路

单文件 exe：`xhh-cli.exe`（在 PATH 里）。匿名搜索与读评论不需要登录；互动写操作需先 `login` 再执行。

```bash
# 搜帖子（默认 type=link）
xhh-cli search "艾尔登法环" --type link --limit 5

# 搜游戏（价格 / steam_appid / 平台）
xhh-cli search "艾尔登法环" --type game --limit 5

# 综合结果（帖子 + 游戏卡）
xhh-cli search "艾尔登法环" --type general --limit 10

# 看某个帖子的评论树（含楼中楼）
xhh-cli comments 198769120 --limit 20 --sort hot

# 读帖子正文与图（支持帖子 ID 或分享 URL；加 --with-comments 顺带返回热门评论）
xhh-cli read 198769120 --json
xhh-cli read 198769120 --with-comments --json

# 搜帖子顺带拉热门评论（仅支持默认 type=link，不能与 --type game/user 同用；最多登录5帖/匿名3帖，遇风控立即停止）
xhh-cli search "黑神话悟空" --with-comments --comment-top 3

# 本人游戏库（需登录）与游戏评测（只读）
xhh-cli games --limit 20 --json
xhh-cli review 1245620 --limit 10 --json
xhh-cli game-detail 1245620 --json

# Markdown 纯本地预览（零网络）与发帖 dry-run（绝不先加 --yes）
xhh-cli md-render --file article.md
xhh-cli post --title "体验总结" --md-file article.md
# MCP 接入（仅只读 8 工具；--allow-write 兼容保留但不提供写工具）
# 在 MCP 配置中 command 填 xhh-cli，args 填 ["mcp"]（兼容保留 ["mcp","--allow-write"]）
# 当用户说「接入 Claude / Cursor / 配置 MCP」时，建议添加以上 MCP 配置；MCP 仅用于只读查询，需要评论/点赞/发帖时先回到终端用 xhh-cli 不加 --yes 预览确认，再加 --yes 实发

# 自检 / 检查
xhh-cli --selftest
xhh-cli check
```

输出：每次 `search` / `comments` 调用在 `$XHH_OUTPUT_DIR`默认 `D:\Atlas\output\xhh-cli`，可用环境变量 `XHH_OUTPUT_DIR` 自定义位置，显式设置 `XHH_HOME` 时跟随 `XHH_HOME`；Cookie 登录态仍存 `$XHH_HOME`下新建目录，写 `results.json` + `list.md`（评论写 `comments.json`）；`read` 写入 `$XHH_OUTPUT_DIR/read-<link_id>-<毫秒时间戳>/post.json`（时间戳精确到毫秒，同毫秒重复自动追加 `-1`/`-2` 后缀不覆盖）`。终端会打印 `[dir] <路径>` 与清单；终端最多显示前 20 条，完整内容以落盘文件为准。

## 互动写操作（只有用户明确要求时才用）

发评论、点赞、收藏属于用户账号的公开动作。**未经用户明确要求，绝不执行任何写命令。** 本项目调用非官方接口，不符合平台用户协议中第三方工具访问的约定，仅限用户本人账号低频自用，严禁批量营销、刷量控评或代发代评；建议写操作时向用户提示账号风控风险。

1. **先 dry-run 预览（第一次绝不加 `--yes`）**：不带 `--yes` 运行写命令，工具只输出预览，退出码 0，不发网络请求。
2. **把预览给用户确认**：确认帖子 ID、正文、回复对象无误，且用户同意实发后，才加 `--yes` 执行。
3. **绝不自动重试写请求**：写命令失败（包括超时）也不要自动重跑，先把报错给用户看。
4. **看退出码处理**：
   - `2`：参数写错（比如空评论、ID 非数字），修正参数。
   - `1` 且提示「未登录」：请用户自己运行 `xhh-cli login qr` 或 `login sms` 登录。
   - `5`：触发验证码风控（`show_captcha`）。**严禁立即自动重试！** 先冷却 3–10 分钟，再运行 `xhh-cli login token` 或请用户在网页手动过滑块，之后跑 `login status` 确认。
   - `6`：触发 HTTP 429 频率限制或工具内写冷却保护（互动写最小间隔 8 秒、发帖 60 秒，冷却文件 `$XHH_HOME/bin/.rate-state.json` 仅存时间戳）。**严禁自动重试或改参数绕过冷却**，告知用户稍后再试。
5. **频率与风控纪律**：写操作宁慢勿快（工具强制跨进程冷却互动 8s/发帖 60s），不批量刷赞/刷评/发帖、不用 `--with-comments` 批量扫楼；遇到退出码 `5` 或 `6` 必须停止自动重试，冷却 3–10 分钟并报告用户。
6. **命令速查**（除 `limits` 外均需 `--yes` 才实发）：
   - `comment <link_id> --text "内容"`：发顶层评论；楼中楼回复加 `--reply <评论ID> --root <根评论ID>`；带图加 `--img <URL>`。
   - `like <link_id>` / `like <link_id> --undo`：点赞 / 取消点赞。
   - `fav <link_id>` / `fav <link_id> --undo`：收藏 / 取消收藏。
   - `like-comment <comment_id>`：给评论点赞（不支持取消）。
   - `upload <本地图>...`：上传图片到小黑盒图床换 URL（**上传后图片不可删除**）；也可直接用 `post --img 本地路径` 自动上传。
   - `limits`：只读查询发帖限额（不需要 `--yes`，需已登录）。
   - `post --title "标题" --text "正文"`（加 `--markdown` 开关则把 `--text` 按 Markdown 解析）或 `post --title "标题" --md-file 路径.md`（`--text` 未开 `--markdown` 时与 `--md-file` 二选一）：Markdown 中本地图在实发时自动上传替换 URL，外链图默认保留原 URL（加 `--rehost-external` 才转存图床）；先跑 `xhh-cli md-render --file ...` 本地预览 HTML 效果；发帖；dry-run 不会上传图片，加 `--yes` 才先查 limits 再传图再发帖。**实发帖子前必须让用户逐字确认标题与正文**。
   - `vote <link_id> --options id1,id2`：投票（投票通常不可撤销，必须先预览确认选项 ID）。
   - `coin <link_id> [--undo]`：投币 / 取消投币。
   - 查状态用 `login status`；**绝不读取或打印 `$XHH_HOME/bin/cookies.json` 的内容到对话里**。

## 判据：什么时候查小黑盒

- 游戏口碑 / 值不值得买 / 好不好玩 / 剧情讨论
- 游戏攻略 / 配装 / Boss 打法 / 隐藏要素
- 价格 / 史低 / 折扣 / 平台版本（`--type game` 直接给 `steam_appid` 与当前价）
- 社区里的争议、节奏、更新吐槽（`--type link` + `comments` 看楼中楼）

### 黑名单（不要查小黑盒）

- 代码 / 官方文档 / API 用法 → 直接查官方源或 GitHub
- 法律 / 医疗 / 金融 / 政策 → 查权威源
- 批量采集帖子正文/评论树或高频监控刷接口 → 易触发风控，拒绝批量高频执行

## 落盘与交付

1. 先 `search`，看 `list.md` 或终端清单挑帖子。
2. 需要看讨论时 `comments <link_id>`，读 `comments.json` 的 `comments[].sub_comments`。
3. 回复用户时引用帖子标题/作者/数据，附 `[dir]` 路径让用户能回看。
4. 游戏价格用 `games[].price`（当前价）与 `steam_appid`，不要自己换算汇率。

## 已知边界

- 匿名可用；帖子完整正文可用 `xhh-cli read <link_id>` 获取。
- `/bbs/web/link/detail` 返回「请使用 APP 查看」，只能取搜索结果里的标题/摘要/作者/图片。
- 视频帖会返回视频地址、封面与尺寸信息（`video` 字段），但不解析视频画面/语音内容。
- 退出码速查：`0` 成功或预览、`1` 网络/业务/未登录错误、`2` 参数错误（含本地图片预检失败：扩展名/魔数/空文件/超过 20MB）、`4` 搜索无结果或扫码超时/取消、`5` 触发验证码风控（`show_captcha`）、`6` 频率限制（HTTP 429）或触发写冷却保护。`read --with-comments` 遇 5/6 会保留正文落盘 `post.json` 并以 `partial:true` 结束。
- `--type user` 返回用户列表（`users[]`：userid / username / avatar / follower_count）。
- `search` 的 `--sort-filter` / `--time-range` 默认空串（接口默认排序/不限时间）；`comments` 的 `--sort` 为 `hot|new`。

## 验证三件

1. `xhh-cli --selftest` → 打印 `[xhh-cli] selftest OK`。
2. `xhh-cli search "艾尔登法环" --type link --limit 5` → 有命中且 exit 0。
3. `xhh-cli comments <link_id> --limit 5` → 有评论树且 exit 0。

## 不要用于

- 不要用 `read` 反复重试读取私密/已删除/仅 App 特定可见或返回登录限制的帖子；遇到报错如实告知用户，不要绕过。
- 不要高频请求（遵守平台协议，别刷接口）。
- 不要把它当通用搜索引擎替代品：游戏/社区类才查它。