# HANDOFF REPORT — ATH BOT RENAMING INVENTORY & EXECUTION PLAN

**Agent**: teamwork_explorer_rename_2  
**Date**: 2026-11-07  
**Mission**: Requirement R2 — Khảo sát, kiểm kê toàn diện và lập kế hoạch chi tiết để đổi tên bot mới thành **ATH Bot**  
**Destination Report**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_rename_2\rename_inventory.md`  

---

## 1. OBSERVATION

1. **Root Directory & Tree Structure**:
   - Thư mục `bot_ban_moi/` chứa 250 tệp thuộc gói phát hành, gồm:
     * `01_bao_cao/`: 12 tệp báo cáo markdown và logs.
     * `02_so_lieu/`: 5 tệp CSV sweep.
     * `03_ma_de_soi/`: 4 tệp mã nguồn đối chiếu.
     * `04_du_lieu/`: 4 bộ nến JSON.
     * `05_spec/`: Các tệp đặc tả kiến trúc (`ARG-X_v5_1-R3-Local-Edition.md`, `DASHBOARD_SPEC.md`, `DESIGN_RULES.md`, `argx.env.example`).
     * `06_ma_van_hanh/`: Gồm `engine/` (Rust), `api/` (Axum), `shell/` (Go), `argx_src/` (75 tệp TypeScript oracle cũ).
     * `07_dashboard/`: Giao diện React + Vite + TypeScript.
     * `argx/`: Chứa file cấu hình `.env` cho chế độ PAPER dev.
     * `Cargo.toml`, `Cargo.lock`, `MANIFEST.sha256`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `verify_from_csv.py`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`.
2. **Hiện diện của tên cũ (Legacy Naming Patterns)**:
   - `07_dashboard/index.html:10`: `<title>ARG-X — dashboard (P9-4 · localhost)</title>`
   - `07_dashboard/src/Header.tsx:74`: `<strong className="hdr-brand">ARG-X</strong>`
   - `07_dashboard/package.json:2`: `"name": "argx-dashboard"`
   - `07_dashboard/package.json:6`: `"description": "ARG-X dashboard (khung P9-0: Vite + React + TS, chỉ loopback)"`
   - `07_dashboard/vite.config.ts:13`: `const API_PORT = Number(process.env.ARGX_API_PORT ?? 8787);`
   - `06_ma_van_hanh/shell/go.mod:1`: `module argxshell`
   - `06_ma_van_hanh/shell/cmd/argx-shell/main.go:1`: `// Command argx-shell — VỎ PHẦN MỀM của ARG-X (P8-2 / P8-2b).`
   - `06_ma_van_hanh/shell/cmd/argx-shell/supervise.go:86`: `const class = "ArgxShellMainWindow"`
   - `06_ma_van_hanh/shell/internal/ui/settings.go:97`: `const settingsClassPrefix = "ArgxShellSettingsWindow"`
   - `06_ma_van_hanh/shell/internal/paths/paths.go:69`: `devEnv := filepath.Join(abs, "argx", ".env")`
   - `06_ma_van_hanh/shell/internal/paths/paths.go:104, 108`: `filepath.Join(shellExeDir, "argx.exe")`
   - `06_ma_van_hanh/api/src/main.rs:41-45`: `const ENV_FILE_VAR: &str = "ARGX_ENV_FILE";`, `const DIST_DIR_VAR: &str = "ARGX_DIST_DIR";`, `const DEV_ENV_PATH: &str = "argx/.env";`
   - `06_ma_van_hanh/api/src/main.rs:157`: `println!("ARGX_API_OK http://{bind_addr} mode={} loopback_only=true", ...);`
   - `06_ma_van_hanh/engine/tests/backtest_year_1d.rs:94`: `const ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env");`
   - `MANIFEST.sha256:1`: `# MANIFEST.sha256 — ARG-X agent-pack; tao 2026-11-03 00:19:04; 249 tep; 10278144 bytes (9.80 MiB)`
   - `verify_from_csv.py:2`: `verify_from_csv.py — KIỂM CHỨNG ĐỘC LẬP số liệu backtest ARG-X`
   - `README_AGENT.md:1`: `# GÓI KIỂM CHỨNG ĐỘC LẬP — ARG-X`
3. **Môi trường & Công cụ thực thi đã đo đạc thành công**:
   - `python verify_from_csv.py`: Chạy thành công 100% với `$env:PYTHONIOENCODING="utf-8"`, kiểm tra 5 tệp CSV và in bảng xếp hạng.
   - Rust toolchain: GNU toolchain `stable-x86_64-pc-windows-gnu` thiếu `dlltool.exe` trên PATH mặc định, nhưng `dlltool.exe` và `x86_64-w64-mingw32-gcc.exe` đã được xác định nằm sẵn tại:  
     `$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained`.  
     Khi thêm thư mục này vào PATH, `cargo check --workspace` chạy thành công (exit code 0).
   - Go toolchain: `go version go1.22.5 windows/amd64` nằm tại `C:\Users\Admin\go-toolchain\go\bin\go.exe`. Chạy `go test ./internal/...` thành công trên toàn bộ các package logic.
   - Node/npm: `node v22.23.1` có sẵn. `07_dashboard` chưa có thư mục `node_modules` (cần `npm install` trước khi build bundle).

---

## 2. LOGIC CHAIN

1. *Từ Observation 1 và 2*: Tên gọi cũ (`ARG-X`, `argx`, `argxshell`, `ARGX_*`) xuất hiện tại 4 tầng: (1) Giao diện UI Dashboard, (2) Shell Go, (3) API/Engine Rust, và (4) Tài liệu/Báo cáo/Manifest.
2. *Từ Observation 2 (các biến môi trường và đường dẫn hardcoded `argx/.env`)*: Nếu đổi tên một cách thô bạo (xóa thư mục `argx/`, đổi tên biến môi trường mà không có fallback), các script và test case cũ phụ thuộc vào `argx/.env` hoặc `ARGX_BT_*` sẽ lập tức ném lỗi `FileNotFoundException` hoặc `MissingKey`. Do đó, logic đổi tên bắt buộc phải áp dụng nguyên tắc **Non-Breaking Fallback** (ưu tiên đọc tên mới `ath_bot/` / `ATH_*`, nếu không thấy thì tự động dùng tên cũ `argx/` / `ARGX_*`).
3. *Từ việc phân tích môi trường Windows*: Việc đổi tên thư mục gốc `bot_ban_moi/` thành `ath_bot/` trên Windows sẽ vấp phải cơ chế khóa handle của hệ điều hành nếu có bất kỳ tiến trình nền nào đang chạy (VS Code, terminal, background build). Hơn nữa, việc giữ nguyên `bot_ban_moi/` giúp các subagent khác đang làm việc song song không bị gãy đường dẫn. Do đó, quyết định tối ưu là **Giữ nguyên thư mục gốc `bot_ban_moi/`**, chỉ đổi tên toàn bộ nhận diện và cấu trúc bên trong.
4. *Từ Observation 3 (cấu trúc MANIFEST.sha256)*: Định dạng tệp gồm 3 dòng header và 249 dòng tệp theo định dạng TSV 4 cột (`sha256`, `byte_size`, `line_count`, `relative_path`). Bất kỳ sự thay đổi mã nguồn nào cũng đòi hỏi một công cụ Python xác định để quét đệ quy và tạo lại tệp `MANIFEST.sha256` chính xác 100%.

---

## 3. CAVEATS

1. `06_ma_van_hanh/argx_src/` chứa 75 tệp TypeScript là mã nguồn oracle tham chiếu lịch sử (không trực tiếp chạy trong luồng chính của bot Rust/Go). Khuyến nghị giữ nguyên tên thư mục hoặc tạo thư mục tương ứng để tránh thay đổi quá nhiều tệp tĩnh không còn vận hành.
2. Trong `07_dashboard`, `node_modules/` chưa được cài đặt sẵn. Để thực hiện bước kiểm tra build hoàn chỉnh cho dashboard, implementer cần chạy `npm install` trước khi chạy `npm run build`.
3. Kiểm thử GUI Win32 của Go shell (`shell11_test.go`, `shell8b_test.go`) cần môi trường desktop có tương tác (interactive session); trong môi trường terminal không có desktop session, 2 test case liên quan đến kéo chuột (`SetCursorPos`) sẽ bị bỏ qua hoặc báo lỗi không tương tác, đây là giới hạn của môi trường headless, không phải lỗi logic mã nguồn.

---

## 4. CONCLUSION

- Đã hoàn thành bản khảo sát và kế hoạch đổi tên toàn diện, chi tiết tại `rename_inventory.md`.
- Đã xác lập rõ quy chuẩn thương hiệu: **ATH Bot** (UI), `ath_bot` (code/config), `athshell` (Go module), `ath-shell.exe` / `ath_bot.exe` (executables).
- Đã đưa ra khuyến nghị rõ ràng: **Giữ nguyên tên thư mục gốc `bot_ban_moi/`** để đảm bảo an toàn tuyệt đối 100% trên Windows và tính liên tục giữa các subagent.
- Đã cung cấp đầy đủ bảng checklist 46+ vị trí cần sửa đổi kèm giải pháp fallback chống gãy vỡ, cùng script Python tái sinh `MANIFEST.sha256`.

---

## 5. VERIFICATION METHOD

Agent thực thi (Implementer) hoặc người kiểm định có thể độc lập xác minh kế hoạch này bằng các bước:
1. **Kiểm tra Cargo Workspace**:
   ```powershell
   $rustBin = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
   $env:PATH = "$env:USERPROFILE\.cargo\bin;$rustBin;$env:PATH"
   cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
   cargo check --workspace
   ```
2. **Kiểm tra Go Shell**:
   ```powershell
   $env:PATH = "C:\Users\Admin\go-toolchain\go\bin;$env:PATH"
   cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
   go test ./internal/botstate ./internal/dashurl ./internal/envfile ./internal/keys ./internal/paths ./internal/settings
   ```
3. **Kiểm tra Dữ liệu Backtest CSV**:
   ```powershell
   $env:PYTHONIOENCODING = "utf-8"
   cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
   python verify_from_csv.py
   ```
4. **Kiểm tra Bảng băm Checksum**:
   Đối chiếu sau khi áp dụng script `update_manifest.py` được cung cấp trong `rename_inventory.md §5.2`.
