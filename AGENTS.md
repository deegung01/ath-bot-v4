# AGENTS.md — ATH Bot Workspace Instructions

All agents (Orchestrator and Sub-agents) MUST read this file and `GEMINI.md` before taking action.

## Workspace Rules
- **Style**: Karpathy + Ponytail (minimal, surgical, zero bloat). Caveman-lite Vietnamese replies.
- **Hardware**: Optimize for **N6000 / 4GB RAM / 120GB SSD**.
- **Packaging**: Windows `.exe` launcher only — NEVER create `.bat` or `.cmd` files.
- **Tooling**:
  - Use `context7` MCP for unfamiliar library/SDK docs.
  - Use `rg` / `fd` for fast search.
  - Rust toolchain path if missing from PATH: `C:\Users\Admin\.cargo\bin\cargo.exe`.
  - Verify before reporting done (typecheck, build/test, browser/Playwright check with console logs).

## Sub-Agent Harness Cloning Protocol
Every sub-agent spawned in this repo MUST inherit the full harness via `.agents/rules/subagent-harness-inheritance.md` (5-part Harness Packet) AND follow `.agents/rules/skill-and-tool-routing-matrix.md` so each task phase uses its exact matching skills, tools, and MCPs. Barebones sub-agent prompts are strictly prohibited.
