# ADR 0006：MCP 只暴露只读工具，写预览回归 CLI

- Status: Accepted（取代 ADR 0004 第 1 条「MCP 暴露写预览工具」；「MCP 绝不实发写操作」与风控规范继续有效）
- Date: 2026-12-26

## 背景

ADR 0004 曾让 MCP 在 `--allow-write` 下额外暴露 8 个写预览工具。实际使用中，MCP 客户端往往无法提供与终端 CLI 一致的 dry-run 确认与 `--yes` 实发安全闸，写预览留在 MCP 内会诱导 Agent 尝试绕过确认；同时维护两套写预览 schema 与 CLI 写命令也增加了契约漂移风险。

## 决策

1. MCP 固定只暴露 8 个只读工具：`search`、`comments`、`read`、`games`、`review`、`game_detail`、`login_status`、`md_render`。
2. `--allow-write` 保留为向后兼容参数（no-op）：老配置可正常启动，但不再暴露任何 MCP 写工具，仅向 stderr 打印提示。
3. 「MCP 绝不实发写操作」的安全原则不变；所有写预览与实发统一收敛到终端 CLI 的 dry-run 预览 + `--yes` 单一路径。
4. MCP `initialize` 返回 `instructions`，引导模型在需要写操作时到终端运行 `xhh-cli` 对应子命令。

## 理由

- 单一写路径：写操作只经过 CLI 的安全闸（预览→用户确认→`--yes`），避免 MCP 内出现看似可写但实际不发的分叉语义。
- 降低契约漂移：MCP 只读工具与 CLI 只读命令共用同一套 API 实现，减少两套 schema 的同步成本。
- 风控更可控：MCP 侧重只读查询并带熔断，写操作由用户在终端显式确认。

## 代价

- 放弃纯 MCP 无 shell 沙箱内的写预览能力：仅配置 MCP 的客户端无法在对话内直接拿到写预览，需要调用终端 CLI。
