<div align="center">

# SkillLoom

**多 Agent 技能的单一真源（SSOT）管理器与守护进程。**

将分散在 Claude Code、Codex、Cursor、Qoder、CodeBuddy、WorkBuddy、Pi、Kiro 等多个 AI Coding Agent 中的 `SKILL.md` 目录收拢为统一真源——自动收编各 Agent 新安装的技能、彻底消除多副本版本漂移，并清理长期不用的冗余技能，让 AI 上下文更轻、路由更准、减少幻觉。

**简体中文** | [English](./README.md)

[![CI](https://github.com/blueelwang/skillloom/actions/workflows/ci.yml/badge.svg)](https://github.com/blueelwang/skillloom/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/blueelwang/skillloom?color=4f46e5)](https://github.com/blueelwang/skillloom/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange.svg)](https://www.rust-lang.org/)
[![Desktop: Tauri 2](https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20React-24C8DB.svg)](./apps/desktop)
[![Agents: 14 Built-in](https://img.shields.io/badge/Agents-14%20Built--in%20%2B%20TOML-6366F1.svg)](#支持的-agent14-款内置--自定义-toml)

[下载安装](#下载与安装) · [为什么需要 SkillLoom](#为什么需要-skillloom) · [界面预览](#界面预览) · [方案对比](#与现有方案对比) · [核心架构](#核心架构) · [支持的 Agent](#支持的-agent14-款内置--自定义-toml) · [常用 CLI 命令](#常用-cli-命令)

<br />

<img src="./docs/screenshots/matrix.png" alt="SkillLoom Skill × Agent 交互矩阵" width="100%" />

</div>

---

## SkillLoom 是什么？

**SkillLoom** 是一款轻量级开源 **多 Agent 技能管理器与实时守护工具**，CLI 与桌面端共享 100% 同一套 Rust 核心引擎：
- **零依赖单文件 CLI（约 4 MB）**：`skillloom`，所有命令原生支持 `--json`（`watch --json` 输出 NDJSON 流），适合终端日常操作、CI 与 Agent 自动化。
- **原生 Tauri 2 桌面/菜单栏常驻应用**：支持 macOS / Linux / Windows，提供可视化矩阵、内联 Diff 审阅、Token 预算面板与一键 **English / 中文** 界面切换。

你不再需要把同一个 skill 手动复制到 5 个不同的隐藏目录里并祈祷它们不失步——SkillLoom 以 `~/.agents/skills` 为统一中心仓，识别每款 Agent 的原生加载机制，实时监听目录变化，并帮你量化和回收每个 Agent 每次对话默默消耗的 Prompt Token。

---

## 为什么需要 SkillLoom？

只要你在同一台电脑上同时使用两款及以上 AI Coding Agent，本机的 skill 目录很快就会失控。SkillLoom 直击 4 个真实痛点：

| 核心痛点 | 没有 SkillLoom 时的现状 | SkillLoom 的解法 |
|---|---|---|
| **多副本静默漂移** | 同一个 skill 在 `.claude/skills`、`.cursor/skills`、`.qoder/skills`、`.codebuddy/skills` 各有一份；改了其中一份，其他几份悄然过期。 | **单一真源（`~/.agents/skills`）**：按需生成单技能软链（不支持软链的环境自动降级为带 SHA-256 校验的 `Copy` 模式），并自动识别和清理 `NativeHub` 下的重复遮蔽项。 |
| **独立安装与原位更新破坏一致性** | 在 Agent A 内部装了一个 skill，它默认落进 Agent A 私有目录，立刻又产生新副本；或者某款 Agent 原位更新了已软链的 skill。 | **双向实时守护（Auto-Absorb Guardian）**：基于 OS 原生文件事件（`FSEvents` / `inotify` / Win32）同时监听各 Agent 目录与 Hub 中心仓，智能分类（`NewSkill` / `IdenticalDuplicate` / `DriftConflict`），给出文件级 Diff，并自动将 Hub 变更同步给 `Copy` 模式 Agent。 |
| **隐性 Prompt Token 税与幻觉** | 每个激活的 skill 都会在每次会话启动时把描述注入 System Prompt。几十个早就不用的老 skill 每轮都在白烧数千 Token，还容易导致 AI 误触发与幻觉。 | **上下文瘦身 & 冷归档（Context Hygiene）**：按中英文混合规则估算每个 Agent 的启动 Token 预算，融合真实使用日志（Qoder / Codex 等）标出 `STALE` 和 `HEAVY` 技能，支持**一键冷归档**（立刻回收 100% 启动 Token），需要时**一键恢复**原有全部软链。 |
| **误删断链与残留 Hook** | 删掉一个共享 skill，其他 Agent 留下悬空死链，甚至误删自研 Git 仓库，或者在 `settings.json` / `AGENTS.md` 留下每轮报错的残留 Hook。 | **引用计数安全卸载 & 可逆回滚日志**：严格区分 `detach`（解绑单个 Agent）与 `uninstall`（被引用时默认拒绝删除）；**永不删除** `~/dev/skills/` 自研源码；审计配置副作用；所有写操作均记录 JSON 事务日志，随时一键 `undo`。 |

---

## 界面预览

### 1. Skill × Agent 交互矩阵

在一个视图里全局掌控本机所有技能与 Agent 的绑定状态：一眼区分自研 Git 源码（`DEV`，来自 `~/dev/skills/`）与第三方技能（`HUB`），点击单元格即可按 Agent 启停，清晰展示 `Linked` / `Native` / `Copied` / `Override` 状态，支持从 Git、`owner/repo@skill`、本地路径或 `.skill` 压缩包一键安装。

<img src="./docs/screenshots/matrix.png" alt="SkillLoom Skill × Agent 交互矩阵" width="100%" />

### 2. Auto-Absorb 收编队列 & 内联 Diff 审阅

在 Claude Code、Cursor、WorkBuddy 等 Agent 内直接安装或修改了 skill？SkillLoom 会在写入稳定防抖（默认 `1500ms`）后自动捕获，通过 SHA-256 目录树哈希与中心仓比对；遇到内容漂移时直接展示逐文件 Unified Diff，由你决定 **Overwrite Hub（覆盖中心仓）**、**Keep Hub（保留中心仓）** 或 **Mark Override（标记特例覆写）**，绝不静默丢代码。

<img src="./docs/screenshots/intake-diff.png" alt="SkillLoom Auto-Absorb 收编队列与 Unified Diff" width="100%" />

### 3. 上下文瘦身 & 分 Agent Token 预算面板

直观查看每个 Agent 每次对话启动时的 Prompt Token 开销，融合真实调用频次与闲置天数标出 `STALE`（长期未用）和 `HEAVY`（描述过重）的技能。点击 **Archive（冷归档）** 即可把旧技能移出上下文、立即省下 Token 并降低路由干扰；后续想用时切换到 Cold Archive 标签页一键 **Restore**，所有 Agent 关联关系原样恢复。

<img src="./docs/screenshots/hygiene.png" alt="SkillLoom 上下文瘦身与 Token 预算面板" width="100%" />

### 4. SSOT 健康巡检 & 事务回滚日志

一键扫描全机悬空软链、重复物理副本与 `NativeHub` 冗余遮蔽；支持先 **Preview Sync（预演同步）** 再执行修复；每一次同步、归档、收编或卸载都带自动备份和持久化事务日志，任何时候都可以点击 **Undo** 安全回滚。

<img src="./docs/screenshots/doctor-history.png" alt="SkillLoom 健康巡检与可逆事务日志" width="100%" />

---

## 与现有方案对比

| 能力 | 手工写软链脚本 | 一次性 CLI 安装器（如 `npx skills`） | **SkillLoom** |
|---|:---:|:---:|:---:|
| `~/.agents/skills` 单一真源 + `~/dev/skills` 自研双源 | 手动维护 | 部分支持 | **原生内置** |
| `NativeHub` 原生读取感知（零重复上下文遮蔽） | 无 | 部分支持 | **原生内置** |
| 实时守护：捕获在某个 Agent 内直接安装/更新的技能 | 无 | 无 | **原生内置（SafeNotify / AutoSafe）** |
| 版本漂移文件级 Unified Diff 可视化裁决 | 无 | 无 | **原生内置（CLI + 桌面端）** |
| 分 Agent 启动 Token 预算审计 & 闲置技能冷归档/恢复 | 无 | 无 | **原生内置** |
| 引用计数安全卸载 + `AGENTS.md` / `settings.json` 残留审计 | 无 | 无 | **原生内置** |
| 持久化事务日志与一键 `undo` 回滚 | 无 | 无 | **原生内置** |
| 原生桌面/菜单栏应用 + 零依赖 CLI | 无 | 仅 CLI | **双端一体（共享 Rust 核心）** |

---

## 核心架构

```text
  自研 Git 源码仓库                       第三方 / Git / Zip / skills.sh
   ~/dev/skills/<name> ──(软链挂载)──┐                  │
                                     ▼                  ▼
                            ┌──────────────────────────────────┐
                            │   统一中心仓：~/.agents/skills    │
                            └────────────────┬─────────────────┘
                                             │
         ┌───────────────────────────────────┴───────────────────────────────────┐
         ▼                                                                       ▼
   NativeHub / HubOnly（原生直读，绝不建冗余软链）                DedicatedDir（按需软链 / Copy 模式）
   • OpenAI Codex   • Qoder   • Antigravity                     • Claude Code   • Cursor      • Windsurf
   • Pi Agent       • DeepSeek Harness                          • CodeBuddy     • WorkBuddy   • Gemini CLI
                                                                • OpenCode      • Trae        • Kiro

   ▲ 实时文件守护（FSEvents / inotify / Win32）
     • 场景 A：监听各 Agent 私有目录 ──▶ 新安装/改动的副本自动进入收编队列回流中心仓
     • 场景 B：监听 Hub 与自研源码目录 ──▶ 某 Agent 穿透软链原位更新时，自动广播同步至 Copy 模式 Agent
```

### 核心机制说明

- **Native-Hub 零遮蔽感知**：Codex、Qoder、Antigravity、Pi、DeepSeek Harness 本身就会原生扫描 `~/.agents/skills`。SkillLoom 不会在它们的私有目录里重复建软链，并能自动巡检清理历史遗留的重复遮蔽项。
- **双场景兼容闭环**：
  - **场景 A（私有目录落盘）**：Agent 在自己的 `skills/` 下安装了新副本或修改版 → 进入 Intake Queue（默认 `SafeNotify` 通知确认；`AutoSafe` 模式自动收编安全的新增与同内容副本，**遇到漂移冲突始终暂停等你裁决**）。
  - **场景 B（穿透软链原位覆盖）**：像 WorkBuddy 这类 Agent 若通过软链直接把新版本写入了 `~/.agents/skills/<skill>` 或 `~/dev/skills/<skill>` → 所有软链 Agent 自动即时生效，同时 SkillLoom 的 Hub 监听器会立刻检测变更并自动同步给所有 `Copy` 模式 Agent。
- **事务级安全兜底**：所有变更均在 `~/.config/skillloom/backups/` 记录快照与事务日志，支持精确 `undo` 回滚。

---

## 支持的 Agent（14 款内置 + 自定义 TOML）

| Agent ID | 工具名称 | 默认 Skills 目录 | 发现模式 |
|---|---|---|---|
| `claude` | Claude Code | `~/.claude/skills`（支持 `$CLAUDE_CONFIG_DIR`） | `dedicated_dir` |
| `codex` | OpenAI Codex | `~/.codex/skills`（支持 `$CODEX_HOME`） | `native_hub` |
| `qoder` | Qoder | `~/.qoder/skills` | `native_hub` |
| `codebuddy` | CodeBuddy | `~/.codebuddy/skills` | `dedicated_dir` |
| `workbuddy` | WorkBuddy | `~/.workbuddy/skills` | `dedicated_dir` |
| `cursor` | Cursor | `~/.cursor/skills` | `dedicated_dir` |
| `windsurf` | Windsurf | `~/.codeium/windsurf/skills` | `dedicated_dir` |
| `gemini` | Gemini CLI | `~/.gemini/config/skills` | `dedicated_dir` |
| `antigravity` | Antigravity | `~/.agents/skills` | `hub_only` |
| `opencode` | OpenCode | `~/.config/opencode/skills` | `dedicated_dir` |
| `trae` | Trae | `~/.trae/skills` | `dedicated_dir` |
| `pi` | Pi Coding Agent | `~/.pi/agent/skills`（支持 `$PI_CODING_AGENT_DIR`） | `native_hub` |
| `kiro` | Kiro | `~/.kiro/skills` | `dedicated_dir` |
| `deepseek-harness` | DeepSeek Harness (`dsh`) | `~/.dsh/skills` | `native_hub` |

如需接入公司内部 Agent 或覆盖内置配置，只需编辑 `~/.config/skillloom/agents.toml`：

```toml
[[agents]]
id = "my-internal-agent"
display_name = "内部 Agent"
home_dir = "~/.my-agent"
discovery = "dedicated_dir" # 可选："native_hub" / "hub_only"
sync_mode = "symlink"       # 可选："copy"
```

---

## 下载与安装

### 桌面应用（预编译安装包，无需配置 Rust 环境）

直接前往 [GitHub Releases](https://github.com/blueelwang/skillloom/releases/latest) 下载对应平台安装包：

| 平台 | 桌面端安装包 | 独立 CLI 二进制 |
|---|---|---|
| **macOS (Apple Silicon `arm64`)** | [SkillLoom_0.2.0_aarch64.dmg](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_aarch64.dmg) | [skillloom-v0.2.0-aarch64-apple-darwin.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/skillloom-v0.2.0-aarch64-apple-darwin.tar.gz) |
| **macOS (Intel `x86_64`)** | [SkillLoom_0.2.0_x64.dmg](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_x64.dmg) | [skillloom-v0.2.0-x86_64-apple-darwin.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/skillloom-v0.2.0-x86_64-apple-darwin.tar.gz) |
| **Windows (`x86_64`)** | [Setup.exe](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_x64-setup.exe) · [MSI](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_x64_en-US.msi) | [skillloom-v0.2.0-x86_64-pc-windows-msvc.zip](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/skillloom-v0.2.0-x86_64-pc-windows-msvc.zip) |
| **Linux (`x86_64`)** | [AppImage](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_amd64.AppImage) · [DEB](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/SkillLoom_0.2.0_amd64.deb) | [skillloom-v0.2.0-x86_64-unknown-linux-gnu.tar.gz](https://github.com/blueelwang/skillloom/releases/download/v0.2.0/skillloom-v0.2.0-x86_64-unknown-linux-gnu.tar.gz) |

> **macOS 首次打开提示**：开源版本目前尚未购买 Apple 开发者证书签名。拖入「应用程序」后，如提示“无法打开”或“已损坏”，执行以下命令解除隔离即可：
> ```bash
> xattr -cr /Applications/SkillLoom.app
> ```

### 一行命令安装 CLI（macOS & Linux）

```bash
curl -fsSL https://raw.githubusercontent.com/blueelwang/skillloom/main/install.sh | bash
```

### 从源码编译 CLI（需要 Rust 1.85+）

```bash
git clone git@github.com:blueelwang/skillloom.git
cd skillloom
cargo install --path crates/cli
```

### 从源码运行或打包桌面应用（Tauri 2 + React）

```bash
pnpm --dir apps/desktop install
pnpm --dir apps/desktop run tauri dev      # 本地启动桌面窗口 + 菜单栏托盘与实时守护
pnpm --dir apps/desktop run tauri build    # 打包原生 .app / .dmg / 安装包
```

> **纯浏览器演示模式（无需启动 Tauri 后端）**：贡献者或想先体验界面的同学可以直接用脱敏示例数据在浏览器预览全部页面：
> ```bash
> pnpm --dir apps/desktop run dev
> # 打开 http://localhost:1420/?demo=1&lang=zh（支持 &tab=matrix|intake|hygiene|doctor|settings）
> ```

---

## 常用 CLI 命令

```bash
# 1. 扫描本机已安装的 Agent 并体检当前技能健康度
skillloom agents
skillloom doctor
skillloom status

# 2. 审计启动 Prompt Token 预算并冷归档闲置技能
skillloom audit
skillloom archive <stale-skill>      # 立即回收 100% 启动 Token
skillloom restore <stale-skill>      # 随时一键恢复及还原所有软链

# 3. 从 Git、私有库、skills.sh 简写、本地目录或 .skill 压缩包安装
skillloom install vercel-labs/agent-skills@find-skills --agents claude,cursor
skillloom install ~/dev/skills/git-workflow --link-dev --agents claude,codebuddy
skillloom install ./dist/my-skill.skill --agents claude

# 4. 引用计数安全解绑 / 卸载 + 配置文件残留审计
skillloom refs git-workflow          # 查看 Agent 软链及 AGENTS.md / settings.json 中的 Hook
skillloom detach git-workflow --agents claude
skillloom uninstall my-skill --detach-all

# 5. 捕获并收编在单个 Agent 内安装的技能
skillloom absorb scan
skillloom absorb apply claude/new-skill --action absorb --also-link cursor
skillloom watch                      # SafeNotify 实时守护（默认安全通知）
skillloom watch --auto               # AutoSafe（自动收编安全项，冲突必暂停）

# 6. 预演/执行 SSOT 同步、查看差异或回滚任意历史操作
skillloom sync --dry-run
skillloom sync --replace-copies --clean-shadows
skillloom diff my-skill --agent codebuddy
skillloom history
skillloom undo
```

> 所有 CLI 命令均支持 `--json` 输出，便于脚本编排与 Agent 集成（`watch --json` 支持实时 NDJSON 事件流）。

### 输出示例：`skillloom audit`

```text
=== Per-Agent Startup Token Budget ===
AGENT             SKILLS   STARTUP TOKENS   STALE    RECLAIMABLE
------------------------------------------------------------------
codex                 28            ~3634      12          ~1356
antigravity           27            ~3486      12          ~1356
qoder                 27            ~3486      12          ~1356
codebuddy             23            ~2963      10          ~1121
claude                14            ~2097       2           ~346
```

---

## 仓库目录结构

```text
skillloom/
├── crates/
│   ├── agent-registry/      # 14 款内置 Agent 适配器 + TOML 扩展 + 本机自动探测
│   ├── ssot-engine/         # 声明式清单、SHA-256 树哈希、Unified Diff、事务回滚、doctor/status/sync
│   ├── package-lifecycle/   # 多源安装器、Zip Slip 防护、Git 更新检测、引用计数卸载、配置副作用审计
│   ├── auto-absorb/         # OS 原生文件监听、写入防抖、三态分类与场景 A/B 双向传播
│   ├── context-hygiene/     # Prompt Token 预算估算、Agent 使用日志融合、冷归档与恢复
│   └── cli/                 # 零依赖单文件 `skillloom` CLI
├── apps/
│   └── desktop/             # Tauri 2 + React 19 + TypeScript + Tailwind CSS v4 桌面/菜单栏应用（EN / 中文）
└── docs/
    └── screenshots/         # 文档用 2x 高清演示截图
```

---

## 开发与验证

```bash
# Rust Workspace 检查
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check

# 桌面端前端检查
pnpm --dir apps/desktop run typecheck
pnpm --dir apps/desktop run test
pnpm --dir apps/desktop run build
```

---

## 开源协议

[MIT](./LICENSE) © 2026 blueelwang
