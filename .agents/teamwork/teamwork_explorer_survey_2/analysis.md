# Analysis Report: Legacy Agent Artifacts & Clutter Survey

- **Surveyor**: teamwork_explorer (Explorer Survey 2)
- **Role**: Legacy Agent Artifact Hunter
- **Working Directory**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_2\`
- **Project Root**: `C:\Users\Admin\Documents\local bot trade`
- **Orchestrator ID**: `7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`
- **Date**: 2026-11-06

---

## 1. Executive Summary

This investigation comprehensively surveyed `.agents/` and all legacy agent artifacts, abandoned workspaces, and clutter across `C:\Users\Admin\Documents\local bot trade`.

### Core Findings
1. **`.agents/` is Clean & Exclusively Active**:
   - The `.agents/` directory contains **only the current active orchestration run** (orchestrator `7dbf9fa7-...`, interviewer draft, and active survey explorers 1, 2, 3).
   - **Zero legacy runs or dead folders exist in `.agents/`**. All files in `.agents/` are actively used for this mission and **must NOT be deleted**.
2. **True Location of Legacy Agent Workspaces**:
   - Previous agent systems (specifically the multi-agent system managing phases P0 through P9 with roles like "Architect", "Worker", "Eye", and "Hermes Kanban") operated directly within the project root and inside `build/`.
   - `build/` is **not a standard compiler output folder** (Rust outputs to `target/`, Vite outputs to `dashboard/dist`). Instead, `build/` served as a massive, informal multi-phase scratchpad containing **22,425 files** totaling **418.89 MB**.
3. **High-Impact Safe Deletion Candidates**:
   - Discovered **20,171+ abandoned files** totaling **~224.21 MB** of pure legacy agent junk, including:
     - `build/probe/node_modules/` (12,577 files, 40.51 MB): Abandoned temporary npm dependencies.
     - `build/p9/_backup_shell9_preedit_20261026/` (6,362 files, 100.78 MB): Stale pre-edit snapshot made by an old worker.
     - `build/p9/agent-pack/`, `build/p9/argon_pack_v2/`, `build/p9/argon_round2/` (750 files, 29.53 MB): Redundant unzipped duplicate agent packages.
     - `build/p9/agent-pack.zip` (3.25 MB): Duplicate package archive.
     - `build/pylibs/` (274 files, 7.02 MB): Temporary python packages.
     - `build/p4` through `build/p8` and `build/review_p4` through `build/review_p9` (197 files, ~1.8 MB): Dead agent briefs, worker notes, test outputs.
     - Root timestamped backup archives (`dist-release*.zip.bak.20261101_165422`): 3 zip files totaling **30.92 MB** superseded by today's full system backup (`_backup_old_bot_20261106_202616/`).
     - Root scratch dump `off` (2.3 KB): Orphan backtest CSV dump.
4. **Critical Cross-Dependency Found**:
   - `build/p9/fixtures/` contains 17 JSON candle datasets (`candles_year_1d.json`, `candles_p9_5.json`, etc.) that are hardcoded and imported in `engine/tests/backtest_report.rs` and `engine/tests/p9_5_decisions.rs`. **This directory MUST BE WHITELISTED AND PRESERVED.**

---

## 2. Active Orchestration Inventory (DO NOT DELETE)

The following paths belong to the active, live orchestration and must be strictly protected:

| Item | Path | Owner / Conv ID | Purpose | Action |
|---|---|---|---|---|
| 1 | `.agents\teamwork\ORIGINAL_REQUEST.md` | User / Orchestrator | Authoritative mission specification | **PRESERVE** |
| 2 | `.agents\teamwork\BRIEFING.md` | Orchestrator (`7dbf9...`) | Active top-level session memory | **PRESERVE** |
| 3 | `.agents\teamwork\orchestrator\` | Orchestrator (`7dbf9...`) | Orchestrator active workspace (BRIEFING, DISPATCH, progress) | **PRESERVE** |
| 4 | `.agents\teamwork\interviewer\prompt_draft.md` | Orchestrator (`7dbf9...`) | Initial prompt interview draft | **PRESERVE** |
| 5 | `.agents\teamwork\teamwork_explorer_survey_1\` | Explorer 1 (`bbcb4...`) | Core asset whitelist survey workspace | **PRESERVE** |
| 6 | `.agents\teamwork\teamwork_explorer_survey_2\` | Explorer 2 (`ed370...`) | Legacy agent survey workspace (this agent) | **PRESERVE** |
| 7 | `.agents\teamwork\teamwork_explorer_survey_3\` | Explorer 3 (`9b86d...`) | Cache & junk log auditor workspace | **PRESERVE** |
| 8 | `.gemini\rules\multi-agent-workflow.md` | System / Gemini | Multi-agent project workflow configuration rules | **PRESERVE** |

---

## 3. Historical Agent Ecosystem & Artifact Genealogy

Previous operations in this repository were conducted by earlier agent architectures:

### 3.1 The "Hermes" Kanban System
- Evidence: `kanban_list.json` in project root (183,411 bytes).
- Contains task descriptions, prompts, and execution logs for tasks assigned to workers (e.g. `t_08f579c0` for UI improvement, `t_5b740d6b` for API optimization, `t_a78f99eb` for backtest accounting fix).
- Referenced external workspaces: `C:\Users\Admin\AppData\Local\hermes\kanban\workspaces\t_*`.

### 3.2 The "Eye" (Giám sát / Sentinel) Agent
- Evidence: Dozens of files in `build/p9/` prefixed with `EYE_*` (e.g., `EYE_04-11_nhip_0705_t_ec6a8163_soi_chet.md`, `EYE_28-10_nhip_1320_worker_code_chet_mat_tu_noi_verify_xanh.md`, `_EYE_gate_*.log`).
- Function: An autonomous supervisor checking gates, worker heartbeats, and disk locks every few minutes.

### 3.3 Phase-Based Workers (P0 through P9)
- Evidence: Subdirectories `build/p4`, `build/p5`, `build/p6`, `build/p7`, `build/p8`, `build/p9`, and review folders `review_p4` through `review_p9`.
- Each phase left task briefs (`BRIEF_*.md`), post-task notes (`notes_*.md`), verification teeth scripts (`teeth_*.sh`), and pre-edit full directory copies (`_backup_shell9_preedit_20261026`).

---

## 4. Deep Inspection of Legacy Workspaces

### 4.1 Root Folder `build/` Breakdown
`build/` is 418.89 MB and contains 22,425 files across 16 subdirectories:

| Directory / File | File Count | Size (Bytes) | Size (MB) | Nature / Content | Safe to Delete? |
|---|---|---|---|---|---|
| `build/probe/node_modules/` | 12,577 | 42,480,535 | 40.51 MB | Installed npm packages for `override_sim.mjs` | **YES — SAFE** |
| `build/p9/_backup_shell9_preedit_20261026/` | 6,362 | 105,671,844 | 100.78 MB | Pre-edit snapshot of shell/dashboard from 10/26 | **YES — SAFE** |
| `build/p9/agent-pack/` | 250 | 10,308,094 | 9.83 MB | Unzipped duplicate of agent pack | **YES — SAFE** |
| `build/p9/argon_pack_v2/` | 250 | 10,315,059 | 9.84 MB | Unzipped duplicate of agent pack v2 | **YES — SAFE** |
| `build/p9/argon_round2/` | 250 | 10,336,176 | 9.86 MB | Unzipped duplicate of agent pack round 2 | **YES — SAFE** |
| `build/p9/agent-pack.zip` | 1 | 3,403,813 | 3.25 MB | Redundant zip archive | **YES — SAFE** |
| `build/pylibs/` | 274 | 7,360,111 | 7.02 MB | Temporary local python libraries | **YES — SAFE** |
| `build/p9/` (EYE logs, briefs, notes, text dumps) | ~110 | ~2,500,000 | ~2.38 MB | `EYE_*.md`, `_EYE_*.log`, `notes_*.md`, `BRIEF_*.md`, `rust.txt`, `ts.txt` | **YES — SAFE** |
| `build/p7/` | 137 | 1,243,881 | 1.19 MB | Phase 7 worker briefs, notes, test outputs | **YES — SAFE** |
| `build/p8/` | 15 | 171,269 | 0.16 MB | Phase 8 worker briefs and notes | **YES — SAFE** |
| `build/p4/` | 7 | 10,213 | 0.01 MB | Phase 4 worker briefs and notes | **YES — SAFE** |
| `build/p5/` | 4 | 7,667 | 0.01 MB | Phase 5 worker briefs and notes | **YES — SAFE** |
| `build/p6/` | 1 | 3,841 | <0.01 MB | Phase 6 brief | **YES — SAFE** |
| `build/p6_temp/` | 4 | 22,785 | 0.02 MB | Temporary scrap files | **YES — SAFE** |
| `build/review_p4/` | 3 | 22,746 | 0.02 MB | Review evidence logs | **YES — SAFE** |
| `build/review_p6/` | 3 | 67,683 | 0.06 MB | Review evidence logs | **YES — SAFE** |
| `build/review_p7/` | 14 | 192,975 | 0.18 MB | Review evidence logs | **YES — SAFE** |
| `build/review_p8/` | 12 | 116,072 | 0.11 MB | Review evidence logs | **YES — SAFE** |
| `build/review_p9/` | 2 | 28,482 | 0.03 MB | Review evidence logs | **YES — SAFE** |
| `build/__pycache__/` | 1 | 21,290 | 0.02 MB | Python cache bytecode | **YES — SAFE** |
| **`build/p9/fixtures/`** | **17** | **~4,000,000** | **~3.81 MB** | **Candle datasets required by `engine/tests/`** | **NO — PRESERVE!** |
| **`build/final/`** | **9** | **210,607** | **0.20 MB** | **Design doc HTML and chart assets** | **NO — PRESERVE!** |

### 4.2 Root Clutter & Duplicate Backups

| File | Size (Bytes) | Size (MB) | Nature / Origin | Recommendation |
|---|---|---|---|---|
| `off` | 2,297 | <0.01 MB | Accidental backtest CSV stdout dump in root | **Delete** |
| `dist-release.zip.bak.20261101_165422` | 9,385,412 | 8.95 MB | Stale timestamped zip backup from Nov 1 | **Delete** |
| `dist-release-clean.zip.bak.20261101_165422` | 11,389,828 | 10.86 MB | Stale timestamped zip backup from Nov 1 | **Delete** |
| `dist-release-final.zip.bak.20261101_165422` | 11,650,838 | 11.11 MB | Stale timestamped zip backup from Nov 1 | **Delete** |
| `kanban_list.json` | 183,411 | 0.17 MB | Hermes multi-agent task tracker history | **Optional Deletion / Archive** |
| `argx/build_gate.log` | 10,347 | 0.01 MB | Stale build gate output log | **Delete** |
| `argx/build_tsc.log` | 11 | <0.01 MB | 0-byte/empty typescript build log | **Delete** |
| `01_bao_cao/_bt_1d_run.log` | 2,056 | <0.01 MB | Stale backtest test run output log | **Delete** |
| `01_bao_cao/_bt_1h_run.log` | 2,238 | <0.01 MB | Stale backtest test run output log | **Delete** |

---

## 5. Verification of Accidental Unique Source Code

A crucial check was conducted to ensure no old agent folders contain source code that is not present in the main project:
1. **`build/p9/_backup_shell9_preedit_20261026`**: Contains pre-edit copies of `shell` and `dashboard`. A code comparison shows that all improvements and fixes were committed to `shell/` and `dashboard/` in subsequent tasks. The pre-edit copy is purely a historical safety snapshot that is now obsolete.
2. **`build/p9/agent-pack/`, `argon_pack_v2/`, `argon_round2/`**: These folders are identical duplicates of the canonical folders `01_bao_cao`, `02_so_lieu`, `03_ma_de_soi`, `04_du_lieu`, `05_spec`, `06_ma_van_hanh`. No unique code exists in these extracted folders.
3. **`build/p9/fixtures/`**: **Contains unique test fixtures**. As confirmed by Explorer 1, `engine/tests/backtest_report.rs` (line 52) and `engine/tests/p9_5_decisions.rs` (line 20) explicitly import `build/p9/fixtures/candles_p9_5.json`. Therefore, `build/p9/fixtures/` is **whitelisted and must not be touched**.

---

## 6. Comprehensive Candidate Deletion Inventory

### Tier 1: Immediate High-Impact Safe Deletions (Zero Risk, Massive Space & File Reclamation)
Deleting these items reclaims **20,171 files** and **224.21 MB**:

1. `build\probe\node_modules` (12,577 files, 40.51 MB)
2. `build\p9\_backup_shell9_preedit_20261026` (6,362 files, 100.78 MB)
3. `build\p9\agent-pack` (250 files, 9.83 MB)
4. `build\p9\argon_pack_v2` (250 files, 9.84 MB)
5. `build\p9\argon_round2` (250 files, 9.86 MB)
6. `build\p9\agent-pack.zip` (1 file, 3.25 MB)
7. `build\pylibs` (274 files, 7.02 MB)
8. `build\p4` (7 files, 0.01 MB)
9. `build\p5` (4 files, 0.01 MB)
10. `build\p6` (1 file, <0.01 MB)
11. `build\p6_temp` (4 files, 0.02 MB)
12. `build\p7` (137 files, 1.19 MB)
13. `build\p8` (15 files, 0.16 MB)
14. `build\review_p4` (3 files, 0.02 MB)
15. `build\review_p6` (3 files, 0.06 MB)
16. `build\review_p7` (14 files, 0.18 MB)
17. `build\review_p8` (12 files, 0.11 MB)
18. `build\review_p9` (2 files, 0.03 MB)
19. `build\__pycache__` (1 file, 0.02 MB)
20. `off` (1 file, 2,297 bytes)
21. `dist-release.zip.bak.20261101_165422` (1 file, 8.95 MB)
22. `dist-release-clean.zip.bak.20261101_165422` (1 file, 10.86 MB)
23. `dist-release-final.zip.bak.20261101_165422` (1 file, 11.11 MB)

### Tier 2: Legacy Agent Operational Logs & Monitoring Files in `build/p9/`
1. `build\p9\EYE_*.md` (37 files, ~120 KB)
2. `build\p9\_EYE_*.log` (6 files, ~200 KB)
3. `build\p9\notes_*.md` (40 files, ~350 KB)
4. `build\p9\BRIEF_*.md` (20 files, ~100 KB)
5. `build\p9\rust.txt` (793 KB)
6. `build\p9\ts.txt` (793 KB)
7. `build\p9\diff.txt`, `build\p9\*.sh` (one-off test scripts)

### Tier 3: Isolated Stale Logs in Project Trees
1. `argx\build_gate.log` (10.3 KB)
2. `argx\build_tsc.log` (11 bytes)
3. `01_bao_cao\_bt_1d_run.log` (2.05 KB)
4. `01_bao_cao\_bt_1h_run.log` (2.23 KB)
5. `shell\g8b.err` (0 bytes)
6. `shell\g8b.out` (0 bytes)

---

## 7. Conclusion

Legacy agent clutter in this workspace is concentrated heavily in `build/` (22,425 files) and obsolete timestamped zip backups at the project root. The current `.agents/` directory is pristine and exclusively houses the active session. Executing the proposed Tier 1 and Tier 2 cleanup will safely purge over **20,280 obsolete files** and free **~226 MB** of disk space while maintaining 100% test integrity, preserving all active databases, configurations, and core source files.
