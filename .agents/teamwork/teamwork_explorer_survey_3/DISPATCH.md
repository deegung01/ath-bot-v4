# Dispatch Assignment — Explorer 3 (Cache & Temp File Auditor)

## Identity & Context
- Role: Cache & Temp File Auditor
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3\
- Orchestrator: Project Orchestrator (Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6)
- Original request file: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

## Objective
Survey all temporary files, cache directories, junk logs, and orphaned scratch artifacts across `C:\Users\Admin\Documents\local bot trade`.
1. Search for Python cache directories (`__pycache__`, `*.pyc`, `*.pyo`), pytest cache (`.pytest_cache`), mypy/ruff/tox caches, coverage files (`.coverage`, `htmlcov`).
2. Search for temporary log files (e.g., debug dumps, old rotated logs, test run logs, crash dumps, `.tmp`, `.temp`, `.bak` files) that are not required for ARG-X operations.
3. Check for any stray scratch scripts, ad-hoc test scripts, or unused temporary artifacts left in root or subdirectories.
4. Distinguish between operational logs (if any are actively required) vs junk logs.
5. Provide a candidate deletion list with exact paths, file sizes, and safety justification.
6. Report your findings in `analysis.md` and complete a structured `handoff.md` in your working directory.

## 2026-11-06T13:57:45Z
You are teamwork_explorer assigned to audit temporary files, cache directories, junk logs, and orphaned scratch artifacts across C:\Users\Admin\Documents\local bot trade.
Your working directory is: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3\
Your parent orchestrator is: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6

Read the following files first:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3\DISPATCH.md

Your task:
1. Search for Python cache files and directories (__pycache__, *.pyc, *.pyo, etc.).
2. Search for test caches, lint caches, coverage data (.pytest_cache, .ruff_cache, .mypy_cache, .coverage, etc.).
3. Search for temporary log files, debug logs, crash logs, .tmp/.temp files, test outputs, or scratch test scripts.
4. Verify if any log files are currently active/necessary vs historical junk.
5. Create a comprehensive candidate deletion list of all cache, temp, and junk files with exact paths, sizes, and reasons.
6. Record your findings in analysis.md and complete handoff.md in your working directory.
7. Send a message to your parent orchestrator (7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6) when complete.

## 2026-11-06T14:16:28Z
**Context**: Status check on cache, temp, and junk log audit
**Content**: It has been 16 minutes since dispatch. Please report your current scanning status and progress.
**Action**: Update progress.md with your current step and findings.
