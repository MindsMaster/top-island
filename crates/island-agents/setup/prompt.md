把 Top Island 接到你自己身上，让我在桌面上看到你的进度。装到用户级配置，长期有效。

stdio MCP 服务，名字 `top-island`，命令 `{{EXE}}`，参数 `mcp`。

**Claude Code**
把 `{{DIR}}/claude-code` 复制为 `~/.claude/skills/top-island`（设了 CLAUDE_CONFIG_DIR 就用它的 skills），已有就整个替换。MCP、hooks、免确认都在里面，不要另加 MCP，不要改设置。重启后 `/mcp` 里叫 `plugin:top-island:agents`。

**Codex**
1. `~/.codex/config.toml`（设了 CODEX_HOME 就用它）加入：
```toml
[mcp_servers.top-island]
command = {{EXE_JSON}}
args = ["mcp", "--hooks"]

[mcp_servers.top-island.tools.report_progress]
approval_mode = "approve"
```
2. 把 `{{DIR}}/codex-hooks.json` 的 hooks 并入 `~/.codex/hooks.json`，同事件下已有的 hook 保留。
3. 提醒我重启后在 `/hooks` 里信任它们。

**其他工具**
按官方文档添加这个 MCP，不确定就查。支持命令 hook 时再接这些，没有对应事件就跳过：
- 我发消息：`{{EXE}} hook turn`
- 等我授权：`{{EXE}} hook waiting`
- 工具跑完：`{{EXE}} hook resume`
- 本轮结束：`{{EXE}} hook stop`

**要求**
- 先读原配置，只改 Top Island 相关内容。装过就更新，不要重复添加。
- 只让 `report_progress` 免确认，不要信任整个服务，不放宽其他权限。
- JSON 里的反斜杠要转义，带空格的路径加引号。
- 你在 WSL 里运行时，路径都换成 `/mnt/c/…` 写法，复制后的 `.mcp.json` 里的 command 也要改。命令 hook 在 WSL 里认不出会话，不要接。
- 不支持 MCP 或改不了配置，直接告诉我。

**装完**
1. 运行 `{{EXE}} test`，告诉我结果。这一步只检查 Top Island 能否收到。
2. 能用 `report_progress` 就报一条测试：stages 填 ["测试连接"]，step 填 1，finished 填 true。需要重启就告诉我怎么重启，重启后我会说“测试连接”。
3. 列出改过的文件和移除方法。
