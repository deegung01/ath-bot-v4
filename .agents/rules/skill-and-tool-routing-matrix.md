# Mandatory Skill, Tool & MCP Routing Matrix (All Domains)

Every agent and sub-agent MUST consult this matrix before acting so each sub-task uses the exact specialized skill, tool, and MCP instead of guessing or relying on 1-2 generic skills.

## 1. UI / UX & Frontend Design (Sub-phase Routing)
- **Design System & Aesthetic Direction**: `ui-ux-pro-max` (`python "C:\Users\Admin\.gemini\config\skills\ui-ux-pro-max\scripts\search.py" "<query>" --design-system`), `impeccable` (`SKILL.md` + `reference/craft-floor.md` + `reference/mode-operate.md`), `design`, `design-system`, `brand`. Benchmark against real products via `search_web` / `StitchMCP` / `figma_figma`.
- **Layout, Proportions & Responsive (Bố cục & Tỷ lệ)**: `impeccable/reference/layout.md`, `impeccable/reference/adapt.md`, `frontend-design`, `frontend-ui-engineering`.
- **Color Palette & Tokens (Phối màu & Elevation)**: `ui-ux-pro-max` (`--domain color`), `impeccable/reference/colorize.md`, `tailwind-design-system`, `ui-styling`, `theme-factory`.
- **Typography, Hierarchy & UX Copy**: `impeccable/reference/typeset.md`, `impeccable/reference/clarify.md`, `ui-ux-pro-max` (`--domain typography`).
- **React / Component Architecture & N6000 Performance**: `vercel-composition-patterns`, `vercel-react-best-practices`, `vercel-react-view-transitions`, `impeccable/reference/animate.md`.
- **Polish, UX Audit & Real Browser Verification (Hard Gate)**: `impeccable` (`polish.md`, `critique.md`, `audit.md`, `distill.md`), `web-design-guidelines`, `a11y-debugging`, `debug-optimize-lcp`, `webapp-testing` (`playwright` MCP), `browser-testing-with-devtools` (`chrome-devtools-mcp`). Never pass UI on `tsc`/build alone.

## 2. Backend / Rust / Bot Logic / Multi-Network
- **Architecture & Contracts**: `codebase-design`, `api-and-interface-design`, `domain-modeling`, `sequential-thinking` MCP.
- **Implementation**: `karpathy-guidelines`, `ponytail`, `surgical-patch`, `incremental-implementation`.
- **Library / Crate / SDK Docs (Never Guess)**: `context7` MCP, `fetch`, `search_web`.
- **Hardware Efficiency (N6000 / 4GB RAM)**: `performance-optimization`.

## 3. Security, Keys & Trading Safety
- **Guardrails**: `security-and-hardening` (default `MODE=PAPER`, permanent Private Key masking, strict RPC/host validation, no secrets in logs/URLs).

## 4. Debugging, Investigation & Code Review
- **Root-Cause Diagnosis**: `investigate-first`, `systematic-debugging`, `diagnosing-bugs`, `debugging-and-error-recovery`.
- **Code Search & Blast Radius**: `rg` / `fd`, `codegraph` (if `.codegraph/`), `code-review-graph` MCP, `git` MCP.
- **Quality & Anti-Bloat Review**: `code-review-and-quality`, `ponytail-review`, `ponytail-audit`.

## 5. Verification, Testing & Git
- **Completion Proof**: `verification-before-completion`, `verify-and-stop`, `test-driven-development`.
- **Git & Docs**: `caveman-commit`, `documentation-and-adrs`.

## Color Discipline & Visual Self-Evaluation Gate (Bắt buộc cho mọi task UI)
1. **Operate Color Discipline (`impeccable/colorize.md` + `mode-operate.md`)**:
   - Canvas trung tính chroma thấp, phân tầng bề mặt rõ ràng (`canvas` < `surface` < `elevated`) bằng viền 1px mảnh, tuyệt đối không dùng glow/neon trang trí hay trộn nền ánh navy với accent xanh lá/teal.
   - Tối đa **1 màu nhấn (brand/action accent)** chỉ dành cho CTA chính, tab đang chọn và focus ring.
   - Status pills/chips dùng nền trung tính + chấm trạng thái `6px`; màu semantic (`success`, `error`, `warning`) chỉ dùng khi có trạng thái thật, không lạm dụng lên tiêu đề tĩnh hoặc thẻ số liệu.
   - Khai báo màu tập trung qua CSS variables (`:root`), cấm hardcode hex trong React components; kiểm tra tương phản tối thiểu WCAG AA (`4.5:1` cho body text).
2. **Mandatory Visual Self-Evaluation Gate**:
   - Trước khi báo hoàn thành, bắt buộc chụp Playwright (desktop + mobile) và đọc trực tiếp ảnh bằng `read_file`.
   - Tự chấm điểm công tâm theo `impeccable/reference/critique-rubric.md` (phân tích rõ điểm mạnh/điểm còn yếu của phối màu, bố cục, tương phản) thay vì chỉ báo "đã đẹp".
