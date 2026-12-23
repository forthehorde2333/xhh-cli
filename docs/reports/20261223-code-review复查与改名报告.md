# xhh-cli 改名与 code-review 复查报告

日期：2026-12-23

## 改名结果（Native 执行）
- Cargo package 改为 `xhh-cli`，crate 改为 `xhh_cli`，二进制 `xhh-cli.exe`，自检文本 `[xhh-cli]`。
- 技能目录 `skills/xhh-cli/`（frontmatter `name: xhh-cli`），游戏触发词全部保留；本机 `~/.agents/skills/xhh-cli/` 已安装并生效。
- 默认 `XHH_HOME` 改为 `~/.xhh-cli`，未设 `XHH_HOME` 且新目录不存在而旧目录有 `bin/cookies.json` 时回退旧目录（测试覆盖 4 种情况）；本机实测免重新登录。
- 本机 `~/.cargo/bin/xhh-cli.exe` 已就位，旧 `xhh-search.exe` 与旧 `~/.agents/skills/xiaoheihe-search/` 已删除。新增 ADR 0003 记录决策。

## code-review 两轴复查（固定点 `5a2f34f...HEAD`）
并行派 fresh 子代理 Standards 与 Spec 两轴审查，汇总并逐条核实：

### Standards 轴
- 原始报告：硬违反 4 项（登录与上传 token/callback 阶段退出码 5 丢失；`--link-tag` 与 ADR2 固定 27 矛盾；英文 `connect:/read:` 前缀；`docs/README.md` 引用 ADR 编号及 `Cargo.toml` description 过时）+ Baseline 判断项若干（重复代码、action 字符串分发、死代码常量、`save_pending` 未设 0600）。

### Spec 轴
- 原始报告：Important 3 项（匿名读未顺带本地 cookie；登录/搜索 show_captcha 退出码未全为 5；`limits` 只调用不校验返回额度）+ Minor 4 项（post dry-run 未展示全部 form 字段、`favour` 用 `"1"` 与 spec 早期文本 `True` 不一致、Set-Cookie 未过滤域、`--link-tag` 与 `.gitignore` 属未列范围）。

## 核实与修复裁决
**已修复并补回归测试**（`tests/review_fix2_test.rs` 5 用例，另更新旧测试）：
1. `request_raw` 在 HTTP 状态判断前先识别顶层 `status=show_captcha` 返回 `ClientError::CaptchaRequired`；`api::search`/`api::comments`、`auth` 的 `sms_send`/`sms_verify`/`verify_2fa_with_client`/`qr_start` 返回 `ClientError` 不再抹成字符串，`main` 统一按 `exit_code()` 映射退出码 **5**。
2. `upload/token/v2` 与 `upload/callback/v2` 改包 `UploadError::Client`（原 `Local(e.to_string())`/`to_string()` 使 `is_captcha` 失效），遇风控退出码为 5。
3. 匿名 `search`/`comments` 改用 `Client::with_local_cookie_header`，本地有 `cookies.json` 时自动携带以降低风控。
4. 发帖 `--yes` 在 `get_post_limits` 后真正校验 `can_post_link`（为 false 拒绝发帖且不进入上传）及 `max_words`/`max_title_len`/`max_image_num`（返回字段存在时按 Unicode 字数与图片数检查）。
5. `link_tag` 固定为 `"27"`，CLI 显式传 `--link-tag` 报错（退出码 2），与 ADR2 决策一致；README/SKILL/USAGE 同步去掉 `--link-tag`。
6. `post` dry-run 的 `preview` 改为完整待发 form 字段（含 `text` JSON 串、`hashtags`、`view_limit` 等，图片 url 用 `待上传:` 占位）。
7. 英文前缀 `connect:/read:` 改中文；删除死常量 `UA_VERSION_CHECK`；`save_pending` Unix 下设 `0o600`；`Cargo.toml` description 更新；`docs/README.md` 去掉直接引用 ADR 编号并索引 `adr/README.md`。

**裁决不改（Ruling）**：
- `favour` 继续发 `"1"`/`"0"`：甲阶段真机点赞与取消均已实测成功，上游接受 `1`/`0`，不因 Python bool 文档字面而破坏已验证路径。
- `Set-Cookie` 吸收保持现状：只写回本地 `cookies.json`，不做跨域请求转发，域名校验风险不成立；Expires 属性会出现在逗号分隔的 cookie 头里，维持现有兼容处理。
- 不做大规模重构类 Baseline smell（如 `action` 字符串改枚举重构）：本次为改名收尾，避免无行为收益的扩散改动。

## 验证
- `cargo test`：19 个测试套件全部通过（exit 0）。
- `cargo build --release` 成功；`~/.cargo/bin/xhh-cli.exe` 已重新覆盖为修复后的最新版本。
- 真机只读验证：`xhh-cli --selftest` OK、`xhh-cli login status` 仍为已登录；`post` dry-run 预览完整 form 字段、退出码 0、零网络请求。
- 未执行公开动作（未合并 main、未改 GitHub 仓库名、未 push、未发 Release），等待用户单独批准。