---
name: xiaoheihe-search
description: 把小黑盒当游戏社区信息源：查游戏评价/攻略/价格/社区讨论时，用 xhh-search 搜帖子、游戏、评论树并落盘。触发词：小黑盒、xiaoheihe、盒友怎么说、游戏口碑、好玩吗、值不值得买、攻略、史低/打折、DLC、Boss、guide/review（游戏名+这些词组合）。不要用于：代码/官方文档/法律/医疗类问题，或需登录才能看的帖子正文。
whenToUse: 用户问游戏口碑/值不值得买/好玩吗/攻略/Boss 打法/价格史低/社区争议时；或明确说「小黑盒/xiaoheihe/盒友怎么说」时；或「游戏名 + 这些词」的组合提问时。
---

# 小黑盒搜索（xiaoheihe-search）

小黑盒是游戏社区。查「玩家的真实评价、攻略、价格、社区讨论」时，它常比通用搜索更有料。

## 当前链路

单文件 exe：`xhh-search.exe`（在 PATH 里）。匿名可用，不需要登录。

```bash
# 搜帖子（默认 type=link）
xhh-search search "艾尔登法环" --type link --limit 5

# 搜游戏（价格 / steam_appid / 平台）
xhh-search search "艾尔登法环" --type game --limit 5

# 综合结果（帖子 + 游戏卡）
xhh-search search "艾尔登法环" --type general --limit 10

# 看某个帖子的评论树（含楼中楼）
xhh-search comments 198769120 --limit 20 --sort hot

# 自检 / 检查
xhh-search --selftest
xhh-search check
```

输出：每次调用在 `$XHH_HOME`（默认 `~/.xiaoheihe-search`）下新建目录，写 `results.json` + `list.md`（评论写 `comments.json`）。终端会打印 `[dir] <路径>` 与清单；终端最多显示前 20 条，其余提示见 `results.json` / `comments.json`（完整内容始终落盘）。

## 判据：什么时候查小黑盒

- 游戏口碑 / 值不值得买 / 好不好玩 / 剧情讨论
- 游戏攻略 / 配装 / Boss 打法 / 隐藏要素
- 价格 / 史低 / 折扣 / 平台版本（`--type game` 直接给 `steam_appid` 与当前价）
- 社区里的争议、节奏、更新吐槽（`--type link` + `comments` 看楼中楼）

### 黑名单（不要查小黑盒）

- 代码 / 官方文档 / API 用法 → 直接查官方源或 GitHub
- 法律 / 医疗 / 金融 / 政策 → 查权威源
- 需要登录才能看的帖子正文 → 本工具匿名拿不到，直说边界

## 落盘与交付

1. 先 `search`，看 `list.md` 或终端清单挑帖子。
2. 需要看讨论时 `comments <link_id>`，读 `comments.json` 的 `comments[].sub_comments`。
3. 回复用户时引用帖子标题/作者/数据，附 `[dir]` 路径让用户能回看。
4. 游戏价格用 `games[].price`（当前价）与 `steam_appid`，不要自己换算汇率。

## 已知边界

- 匿名可用；帖子完整正文接口需要 `x_xhh_tokenid`（登录态），本工具不覆盖。
- `/bbs/web/link/detail` 返回「请使用 APP 查看」，只能取搜索结果里的标题/摘要/作者/图片。
- 视频帖不解析视频内容。
- 搜索无结果时退出码 4；参数错误退出码 2；网络/接口错误退出码 1。
- `--type user` 返回用户列表（`users[]`：userid / username / avatar / follower_count）。
- `search` 的 `--sort-filter` / `--time-range` 默认空串（接口默认排序/不限时间）；`comments` 的 `--sort` 为 `hot|new`。

## 验证三件

1. `xhh-search --selftest` → 打印 `[xhh-search] selftest OK`。
2. `xhh-search search "艾尔登法环" --type link --limit 5` → 有命中且 exit 0。
3. `xhh-search comments <link_id> --limit 5` → 有评论树且 exit 0。

## 不要用于

- 不要用于需要登录态的帖子正文（匿名拿不到）。
- 不要高频请求（遵守平台协议，别刷接口）。
- 不要把它当通用搜索引擎替代品：游戏/社区类才查它。