# Project Harness & Rules (`ATH Bot`)

## Core Constraints
- **Code quality (`karpathy-guidelines` + `ponytail`)**: Smallest correct change, surgical edits, zero overbuilding, no unused dependencies or speculative abstractions.
- **Hardware budget**: Target machine is **Intel N6000 / 4GB RAM / 120GB SSD** — prioritize ultra-lightweight runtime, low memory footprint, and fast startup.
- **Zero `.bat` / `.cmd` policy**: Strictly forbidden to create or ship `.bat` or `.cmd` files anywhere in the repo or release bundle.
- **Safety**: Default to `MODE=PAPER` / dry-run; never expose private keys in UI/logs after entry; never spend real funds or deploy to production without explicit user approval.
- **Communication**: Reply in Vietnamese, Caveman-lite + Ponytail style (short, plain, answer first). Code, identifiers, and commit messages in English.
- **Verification**: Never claim done without running real verification commands/tools (`tsc --noEmit`, `cargo check`/`cargo test`, Playwright/DevTools runtime checks).
- **Skill & MCP Routing**: All agents and sub-agents MUST follow `.agents/rules/skill-and-tool-routing-matrix.md` to pick the exact skills/tools/MCPs for each sub-phase (UI layout, color, typography, audit, backend, security, debugging, verification).

---

# MANDATORY SUB-AGENT HARNESS CLONING PROTOCOL (ADN INJECTION)

See `.agents/rules/subagent-harness-inheritance.md` (mirrored here for every session):

1. **No Barebones Spawning:** Orchestrator MUST NEVER spawn a sub-agent with a short bare prompt. Every sub-agent prompt MUST include the full 5-part **Harness Packet**:
   - **[1. Bản sao Luật & Ràng buộc (Rules & Constraints)]:** Instruct sub-agent to read `GEMINI.md` / `AGENTS.md` first, plus inline core rules (Karpathy + Ponytail, N6000/4GB RAM/120GB SSD lightweight constraint, zero `.bat`/`.cmd`, Caveman output).
   - **[2. Chỉ định đích danh Skills phải nạp + Open Arsenal Discovery]:** Provide baseline `SKILL.md` paths AND instruct the sub-agent to scan `C:\Users\Admin\.gemini\config\skills\`, `C:\Users\Admin\.gemini\config\plugins\`, and `C:\Users\Admin\.gemini\antigravity\builtin\skills\` to dynamically load any additional relevant skills — never box workers into a fixed list.
   - **[3. Vũ khí MCP, Công cụ Kiểm định & Tool Escalation]:** List available MCPs/CLI tools (`context7`, `StitchMCP`, `figma_figma`, `canva_canva`, `chrome-devtools-mcp`, `playwright`, `sequential-thinking`, `code-review-graph`, `codegraph`, `fetch`, `git`, `memory`, `filesystem`, `supabase_mcp`, `rg`/`fd`/`gh`/`uv`/`repomix`). Workers MUST proactively use relevant MCPs and have the explicit right to **request additional MCPs/tools/helpers** from the Coordinator if needed instead of faking workarounds. Require citing exact skills & tools actually executed in the handoff.
   - **[4. Trí nhớ Công việc & Bàn giao (Shared Working Memory)]:** Pass current architecture/plan (`PROJECT.md`, `specs/plan.md`, `specs/tasks.md`) + exact outputs from prior sub-agents (files, function/variable names, DOM IDs).
   - **[5. Vai trò & Phạm vi Nhiệm vụ (Role & Scoped Task)]:** Specify exact role, task ID, allowed file list, and required handoff summary (new functions/IDs/paths created).
