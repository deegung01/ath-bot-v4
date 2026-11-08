# Task Assignment: Adversarial Stress Testing & UI Robustness (Challenger 1)

## Context
You are Challenger 1 (`challenger_dash_1`) on the Independent Verification Committee.
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_1\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`

## Adversarial Challenge Scope
Act as an adversarial verifier. Probe for edge cases, runtime crashes, and defects in the redesigned React dashboard:
1. **Edge Case & Null Data Handling**:
   - Check `src/views/SwapDetailView.tsx`, `src/App.tsx`, `src/components/DecisionCard.tsx` for potential runtime crashes when:
     * `market.data.swap` is null or `available = false`
     * `market.data.prices.perSource` is empty or has only 1 source
     * `market.data.pool.candidates` is empty or has no chosen candidate
     * `ledger.data.rows` is empty
   - Confirm that `format.ts` renders `—` gracefully and never throws unhandled exceptions.
2. **External Leakage & Offline Integrity Scan**:
   - Inspect the built bundle in `bot_ban_moi/07_dashboard/dist/` and `release/ATH-Bot/dashboard/dist/`.
   - Check `index.html` and bundled JS/CSS for any external network calls (e.g. `fonts.googleapis.com`, external CDNs, unproxied external URLs).
   - Verify that all fonts and scripts are 100% self-hosted and offline-ready.
3. **Relative Path Resolution & Broken Assets**:
   - Confirm all asset links in `dist/index.html` use relative paths (`./assets/...`, `./vendor/...`).
   - Verify that all referenced assets exist on disk and return valid contents.
4. **Zero .bat Attack**:
   - Adversarially check the entire repository to ensure no sneaky `.bat` or `.cmd` files exist.

## Output Requirements
Write your adversarial test report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_1\handoff.md`.
Explicitly declare your verdict: `APPROVE` or `REQUEST_CHANGES`.
Send a completion message to the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).


## 2026-11-07T17:42:35Z
You are Challenger 1 (`challenger_dash_1`).
Working Directory: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_1\`
Original Request: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md`
Master Project Spec: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md`
Worker Handoff: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dash_1\handoff.md`
Dispatch File: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_1\DISPATCH.md`

Read `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md` and your `DISPATCH.md` first.
Your mission is to adversarially challenge and stress-test the redesigned React dashboard:
1. Probe for edge cases, null data handling, and potential runtime exceptions in `SwapDetailView.tsx`, `App.tsx`, and `DecisionCard.tsx`.
2. Inspect built bundles in `dist/` and `release/ATH-Bot/dashboard/dist/` for any external network calls (CDNs, Google Fonts, unproxied URLs).
3. Verify all asset links use relative paths (`./assets/...`, `./vendor/...`) and exist on disk.
4. Scan for any `.bat` or `.cmd` files.
5. Write your adversarial report to `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_dash_1\handoff.md` with explicit verdict `APPROVE` or `REQUEST_CHANGES`.
When done, message the orchestrator (`556138a6-5ab0-4261-a088-08990b47f83c`).


## 2026-11-07T17:58:31Z
**Context**: Independent Verification Status Check
**Content**: Heartbeat check. Please update your progress.md with your current verification status and estimated time to deliver handoff.md.
**Action**: Continue testing and update progress.md.
