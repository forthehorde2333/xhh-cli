# 0003 更名 xhh-cli 与数据目录兼容策略

Status: Accepted

## 背景

工具已从匿名搜索扩展为支持登录、互动、图床上传、发帖、投票与投币的完整社区 CLI。原名 `xiaoheihe-search` / `xhh-search` 只反映了搜索能力。用户拍定采用方案 C（彻底统一更名），仓库与命令一并改名。

## 决策

1. **统一命名为 `xhh-cli`**：Cargo package 为 `xhh-cli`（crate `xhh_cli`），二进制为 `xhh-cli.exe`，技能 frontmatter name 为 `xhh-cli`，GitHub 仓库原地改名为 `xhh-cli`（利用 GitHub 旧链接重定向保留跳转）。
2. **默认数据目录迁往 `~/.xhh-cli`，但保留旧目录 cookie 回退**：环境变量仍为 `XHH_HOME`；未显式设置时，若新目录尚不存在且旧目录 `~/.xiaoheihe-search` 存在 `bin/cookies.json`，继续使用旧目录。这样现有用户升级后无需重新扫码登录；用户手动把旧目录改名为 `.xhh-cli` 后即切换至新目录。
3. **本机旧文件在确认新文件可用后精确移除**：安装并验证 `xhh-cli.exe` 与 `xhh-cli` 技能后，删除旧 `xhh-search.exe` 与旧 `xiaoheihe-search` 技能目录；旧数据目录不删除、不移动。
4. **技能游戏类触发词保持不变**：保留游戏口碑、好玩吗、攻略、史低等既有触发词。

## 后果

- 命令名变更对写死 `xhh-search` 的旧脚本有破坏性；GitHub 旧仓库 URL 由平台重定向兜底，但本地 origin 需在仓库改名后 `git remote set-url` 指向新地址。
- 数据目录回退逻辑避免强迫老用户重新登录；新旧目录都不存在时默认使用 `~/.xhh-cli`。
- 详见实现与验证记录：`../reports/20261223-乙阶段实现与验收报告.md`。
