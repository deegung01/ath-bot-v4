# KẾ HOẠCH KIỂM KÊ & ĐỔI TÊN ĐỒNG BỘ THÀNH "ATH BOT"
**Dự án**: ATH Bot (Local Trading Bot - Arbitrum One WETH/USDT)  
**Tác giả**: Teamwork Explorer (Renaming Specialist)  
**Ngày lập**: 2026-11-07  
**Phạm vi**: Toàn bộ hệ thống mã nguồn, tài liệu, dashboard, manifest và cấu hình tại `bot_ban_moi/`  

---

## 1. TỔNG QUAN & CHIẾN LƯỢC ĐỔI TÊN

### 1.1. Mục tiêu
Thực hiện yêu cầu **R2** từ chỉ đạo của người dùng:
> "Đổi tên bot mới thành **ATH Bot** (hoặc `ath_bot`, `ATH-Bot` tùy ngữ cảnh mã nguồn/tài liệu) một cách đồng bộ và nhất quán trên toàn bộ hệ thống: giao diện dashboard `07_dashboard`, mã vận hành `06_ma_van_hanh`, cấu hình dự án (Cargo.toml, package.json, v.v.), tiêu đề tài liệu hướng dẫn và mã nguồn. Nhóm tự quyết định việc có đổi tên thư mục gốc `bot_ban_moi/` hay giữ nguyên tên thư mục gốc. Quá trình đổi tên phải đảm bảo không làm gãy bất kỳ đường dẫn, biến môi trường hay bài kiểm thử nào, đồng thời cập nhật lại bảng băm sha256 (`MANIFEST.sha256`) tương ứng nếu các file thay đổi."

### 1.2. Nguyên tắc cốt lõi (Non-Breaking Rebranding)
1. **Bảo toàn 100% khả năng hoạt động (Zero Breakage)**:
   - Các biến môi trường mới (`ATH_*`) phải hỗ trợ fallback về biến cũ (`ARGX_*`) để tương thích ngược.
   - Thư mục cấu hình mới (`ath_bot/`) phải hỗ trợ fallback về `argx/` để các script hiện hành không bị gãy.
   - Cổng API và tín hiệu khởi động: Shell Go hỗ trợ cả `ATH_API_OK` lẫn `ARGX_API_OK`.
2. **Nhất quán thương hiệu (Brand Consistency)**:
   - Toàn bộ giao diện người dùng (UI), tiêu đề tab trình duyệt, header dashboard, tiêu đề tài liệu runbook và readme hiển thị chuẩn: **ATH Bot**.
3. **Bảo vệ tính toàn vẹn (Integrity & Checksum)**:
   - Cung cấp script tự động tính toán lại bảng băm SHA-256 chính xác 100% cho `MANIFEST.sha256`.

---

## 2. ĐÁNH GIÁ THƯ MỤC GỐC: `bot_ban_moi/` HAY `ath_bot/`?

Chủ dự án yêu cầu:
> "Nhóm tự quyết định việc có đổi tên thư mục gốc `bot_ban_moi/` hay giữ nguyên tên thư mục gốc. Quá trình đổi tên phải đảm bảo không làm gãy bất kỳ đường dẫn, biến môi trường hay bài kiểm thử nào."

### 2.1. Phân tích đối chiếu

| Tiêu chí | Giữ nguyên `bot_ban_moi/` | Đổi thành `ath_bot/` |
|---|---|---|
| **Khóa tệp trên Windows (File Lock / Access Denied)** | ✅ **An toàn tuyệt đối 100%**. Không có rủi ro bị khóa file khi các tiến trình background, IDE, subagents khác đang chạy. | ❌ **Rủi ro CỰC CAO**. Trên Windows, nếu bất kỳ tiến trình nào (VS Code, PowerShell, Cargo, Node) đang mở handle trong thư mục, lệnh đổi tên thư mục sẽ ném lỗi `Access is denied` hoặc `Sharing violation`. |
| **Tương tác đa tác nhân (Multi-Agent Coordination)** | ✅ **Không ảnh hưởng**. Các subagent khác (`teamwork_explorer_audit`, orchestrator) đang tham chiếu đường dẫn `bot_ban_moi/` sẽ không bị đứt gãy. | ❌ **Làm gãy tiến trình khác**. Nếu đổi tên giữa chừng, mọi đường dẫn trong orchestrator và các agent khác sẽ bị 404/Not Found. |
| **Đường dẫn trong tài liệu gốc & README** | ✅ Khớp 1:1 với `README.md` ở thư mục gốc (`LOCAL BOT TRADE`). | ⚠️ Cần cập nhật hàng loạt file tài liệu và chỉ dẫn bên ngoài workspace. |
| **Trải nghiệm khách hàng khi bàn giao** | ✅ Khi đóng gói bàn giao cuối cùng, có thể nén hoặc copy ra thư mục phát hành mang tên `ath_bot/` hoặc `ATH_Bot_v1.0/`. | ⚠️ Mang tính hình thức trong giai đoạn dev. |

### 2.2. Khuyến nghị chính thức
👉 **QUYẾT ĐỊNH: GIỮ NGUYÊN TÊN THƯ MỤC GỐC `bot_ban_moi/`** cho toàn bộ quá trình phát triển, kiểm thử và kiểm toán.
- Đổi tên toàn bộ thương hiệu hiển thị, cấu hình, mã nguồn bên trong sang **ATH Bot**.
- Khi đóng gói phát hành (deliverable zip), tạo gói với tên `ATH_Bot_Delivery.zip` giải nén ra `ath_bot/`.

---

## 3. BẢNG QUY ƯỚC ĐẶT TÊN CHUẨN (NAMING CONVENTIONS)

| Ngữ cảnh | Tên cũ (Legacy) | Tên mới chuẩn ATH Bot | Ghi chú quy chuẩn |
|---|---|---|---|
| **Tên thương hiệu hiển thị (Brand Display Name)** | `ARG-X`, `Argon` | **`ATH Bot`** | Dùng cho UI, tiêu đề trang, tài liệu |
| **Tiêu đề Dashboard (UI Title)** | `ARG-X — dashboard (P9-4 · localhost)` | **`ATH Bot — Trading Terminal (localhost)`** | Tab title trong `index.html` |
| **Header Brand (UI Component)** | `<strong className="hdr-brand">ARG-X</strong>` | **`<strong className="hdr-brand">ATH Bot</strong>`** | Trong `Header.tsx` |
| **Gói NPM Dashboard** | `"name": "argx-dashboard"` | **`"name": "ath-bot-dashboard"`** | Trong `07_dashboard/package.json` |
| **Go Shell Module** | `module argxshell` | **`module athshell`** | Trong `06_ma_van_hanh/shell/go.mod` |
| **Go Shell Executables** | `argx-shell.exe`, `argx-drive.exe` | **`ath-shell.exe`, `ath-drive.exe`** | Lệnh và thư mục `cmd/` |
| **Win32 Window Class Prefix** | `"ArgxShellMainWindow"`, `"ArgxShellSettingsWindow"` | **`"AthShellMainWindow"`, `"AthShellSettingsWindow"`** | Tránh trùng class cũ |
| **Rust Binary & Core Executable** | `argx.exe`, `api.exe` | **`ath_bot.exe`, `api.exe`** (hỗ trợ cả hai) | Trong `paths.go` |
| **Tín hiệu API Ready (stdout)** | `ARGX_API_OK <url>` | **`ATH_API_OK <url>`** (hỗ trợ cả `ARGX_API_OK`) | Giao tiếp giữa API Rust & Shell Go |
| **Biến môi trường API Port** | `ARGX_API_PORT` | `ATH_API_PORT` (fallback `ARGX_API_PORT`) | Trong `vite.config.ts`, `api` |
| **Biến môi trường Cấu hình** | `ARGX_ENV_FILE` | `ATH_ENV_FILE` (fallback `ARGX_ENV_FILE`) | Trong `main.rs` |
| **Biến môi trường Dashboard Dist** | `ARGX_DIST_DIR` | `ATH_DIST_DIR` (fallback `ARGX_DIST_DIR`) | Trong `main.rs` |
| **Thư mục cấu hình local** | `argx/` (chứa `.env`) | **`ath_bot/`** (hoặc tạo alias/fallback `argx/`) | Giữ fallback đường dẫn |
| **Biến môi trường Harness Backtest** | `ARGX_BT_*` | `ATH_BT_*` (fallback `ARGX_BT_*`) | Trong `backtest_year_1d.rs` |

---

## 4. BẢNG KIỂM KÊ CHI TIẾT TỪNG TỆP (FILE-BY-FILE INVENTORY)

### 4.1. Phân hệ `07_dashboard`

| # | Tệp | Vị trí / Dòng | Chuỗi hiện tại | Chuỗi thay thế | Mục đích & Rủi ro |
|---|---|---|---|---|---|
| 1 | `07_dashboard/index.html` | Dòng 10 | `<title>ARG-X — dashboard (P9-4 · localhost)</title>` | `<title>ATH Bot — Trading Terminal (localhost)</title>` | Cập nhật tiêu đề tab trình duyệt. Rủi ro: Không có. |
| 2 | `07_dashboard/src/Header.tsx` | Dòng 74 | `<strong className="hdr-brand">ARG-X</strong>` | `<strong className="hdr-brand">ATH Bot</strong>` | Cập nhật logo/thương hiệu ở header UI. |
| 3 | `07_dashboard/src/Header.tsx` | Dòng 75 | `<span className="s m-0">Dashboard P9-4</span>` | `<span className="s m-0">Terminal v1.0</span>` (hoặc `ATH Dashboard`) | Nhất quán thương hiệu. |
| 4 | `07_dashboard/package.json` | Dòng 2 | `"name": "argx-dashboard",` | `"name": "ath-bot-dashboard",` | Định danh package npm. |
| 5 | `07_dashboard/package.json` | Dòng 6 | `"description": "ARG-X dashboard (khung P9-0: Vite + React + TS, chỉ loopback)",` | `"description": "ATH Bot dashboard (Vite + React + TS, loopback only)",` | Mô tả package npm. |
| 6 | `07_dashboard/vite.config.ts` | Dòng 2, 6 | Comment có chứa `ARG-X`, `ARGX_API_PORT` | Đổi thành `ATH Bot`, `ATH_API_PORT` | Comment giải thích cấu hình. |
| 7 | `07_dashboard/vite.config.ts` | Dòng 13 | `const API_PORT = Number(process.env.ARGX_API_PORT ?? 8787);` | `const API_PORT = Number(process.env.ATH_API_PORT ?? process.env.ARGX_API_PORT ?? 8787);` | Fallback an toàn 100%. |
| 8 | `07_dashboard/src/App.tsx` | Dòng 4 | Comment: `hàng 1 = ARG-X + Dashboard P9-4` | Comment: `hàng 1 = ATH Bot + Dashboard` | Tài liệu hóa mã nguồn. |
| 9 | `07_dashboard/tailwind.config.js` | Dòng 4 | Comment: `design-system/arg-x/MASTER.md` | Comment: `design-system/ath-bot/MASTER.md` | Tài liệu hóa. |
| 10 | `07_dashboard/mau_thiet_ke/chi_tiet_swap.html` | Dòng 4 | `<title>ARG-X Dashboard — Chi tiết ...</title>` | `<title>ATH Bot Dashboard — Chi tiết ...</title>` | Tệp HTML mẫu đối chiếu. |

---

### 4.2. Phân hệ `06_ma_van_hanh`

#### A. Go Shell (`06_ma_van_hanh/shell`)

| # | Tệp | Vị trí / Dòng | Chuỗi hiện tại | Chuỗi thay thế | Mục đích & Rủi ro |
|---|---|---|---|---|---|
| 11 | `06_ma_van_hanh/shell/go.mod` | Dòng 1 | `module argxshell` | `module athshell` | Cập nhật Go module path. |
| 12 | `06_ma_van_hanh/shell/cmd/argx-shell/` (Thư mục) | Tên thư mục | `cmd/argx-shell` | `cmd/ath-shell` | Đổi tên lệnh chính của Go shell. |
| 13 | `06_ma_van_hanh/shell/cmd/argx-drive/` (Thư mục) | Tên thư mục | `cmd/argx-drive` | `cmd/ath-drive` | Đổi tên công cụ điều khiển probe. |
| 14 | `cmd/ath-shell/main.go` | Dòng 1, 10, 13 | `Command argx-shell`, `ARG-X` | `Command ath-shell`, `ATH Bot` | Banner & documentation. |
| 15 | `cmd/ath-shell/main.go` | Dòng 25-28 | `"argxshell/internal/..."` | `"athshell/internal/..."` | Cập nhật đường dẫn import Go. |
| 16 | `cmd/ath-shell/main.go` | Dòng 36, 42, 61 | `"argx-shell-goroutines.txt"`, `argx.exe`, `"argx-shell"` | `"ath-shell-goroutines.txt"`, `ath_bot.exe`, `"ath-shell"` | Chuỗi định danh tiến trình. |
| 17 | `cmd/ath-shell/main.go` | Dòng 49, 98, 100, 119 | `ARGX_SHELL_NOGC`, `ARGX_SHELL_SUPERVISED`, `ARGX_SHELL_DIAG` | Hỗ trợ cả `ATH_SHELL_*` lẫn `ARGX_SHELL_*` | Tương thích ngược biến môi trường. |
| 18 | `cmd/ath-shell/main.go` | Dòng 111-112, 159, 167, 177 | `filepath.Join(wd, "argx")`, `argx/.env` | Hỗ trợ tìm `ath_bot/.env` trước, fallback `argx/.env` | Đường dẫn file cấu hình. |
| 19 | `cmd/ath-shell/supervise.go` | Dòng 12 | `"argxshell/internal/winapi"` | `"athshell/internal/winapi"` | Đường dẫn import. |
| 20 | `cmd/ath-shell/supervise.go` | Dòng 54, 86 | `"ArgxShellMainWindow"` | `"AthShellMainWindow"` | ClassName cửa sổ chính. |
| 21 | `internal/paths/paths.go` | Dòng 1, 20, 24, 27 | `ARG-X`, `argx/` | `ATH Bot`, `ath_bot/` | Tài liệu hóa. |
| 22 | `internal/paths/paths.go` | Dòng 69-72 | `filepath.Join(abs, "argx", ".env")` | Kiểm tra `ath_bot/.env`, nếu không có thì đọc `argx/.env` | Fallback mượt mà không làm gãy dev. |
| 23 | `internal/paths/paths.go` | Dòng 104, 108 | `argx.exe` | Thêm `ath_bot.exe`, `ath.exe` vào danh sách ứng viên (trước `argx.exe`) | Tìm nhân Rust linh hoạt. |
| 24 | `internal/ui/ui.go` | Dòng 1, 24-29 | `vỏ ARG-X`, `"argxshell/internal/..."` | `vỏ ATH Bot`, `"athshell/internal/..."` | Comment & imports. |
| 25 | `internal/ui/ui.go` | Dòng 69 | `const mainClassPrefix = "ArgxShellMainWindow"` | `const mainClassPrefix = "AthShellMainWindow"` | Prefix cửa sổ Win32. |
| 26 | `internal/ui/ui.go` | Dòng 1719 | `ARGX_API_OK` | Nhận cả `ATH_API_OK` lẫn `ARGX_API_OK` | Nhận diện tín hiệu sẵn sàng từ API. |
| 27 | `internal/ui/theme.go` | Dòng 246 | `"ARGX_API_OK"` | Thêm `"ATH_API_OK"`, `"ARGX_API_OK"` | Tô màu log trạng thái. |
| 28 | `internal/ui/settings.go` | Dòng 97 | `const settingsClassPrefix = "ArgxShellSettingsWindow"` | `const settingsClassPrefix = "AthShellSettingsWindow"` | Prefix cửa sổ cài đặt. |
| 29 | Toàn bộ tệp `.go` khác trong `shell/internal/` | Các dòng `import` | `"argxshell/internal/..."` | `"athshell/internal/..."` | Đổi đồng bộ toàn bộ import path nội bộ. |

#### B. Rust Engine & API (`06_ma_van_hanh/engine`, `06_ma_van_hanh/api`)

| # | Tệp | Vị trí / Dòng | Chuỗi hiện tại | Chuỗi thay thế | Mục đích & Rủi ro |
|---|---|---|---|---|---|
| 30 | `Cargo.toml` (gốc) & `workspace.Cargo.toml` | Dòng 7 / Dòng 1 | `# ARG-X — workspace Rust` | `# ATH Bot — workspace Rust` | Tiêu đề workspace. |
| 31 | `06_ma_van_hanh/engine/Cargo.toml` | Dòng 1 | `# engine — lõi THUẦN của ARG-X (Rust).` | `# engine — lõi THUẦN của ATH Bot (Rust).` | Comment crate. |
| 32 | `06_ma_van_hanh/engine/src/lib.rs` | Dòng 1 | `//! # engine — lõi THUẦN của ARG-X (bản Rust, P9)` | `//! # engine — lõi THUẦN của ATH Bot (Rust)` | Crate documentation. |
| 33 | `06_ma_van_hanh/api/src/main.rs` | Dòng 41, 43 | `const ENV_FILE_VAR: &str = "ARGX_ENV_FILE";`<br>`const DIST_DIR_VAR: &str = "ARGX_DIST_DIR";` | Thêm hằng số `ATH_ENV_FILE`, `ATH_DIST_DIR` và đọc ưu tiên trước `ARGX_*` | Tương thích ngược biến môi trường. |
| 34 | `06_ma_van_hanh/api/src/main.rs` | Dòng 45 | `const DEV_ENV_PATH: &str = "argx/.env";` | Thử `ath_bot/.env`, nếu không thấy fallback sang `argx/.env` | Tìm file cấu hình an toàn. |
| 35 | `06_ma_van_hanh/api/src/main.rs` | Dòng 156-159 | `println!("ARGX_API_OK http://{bind_addr} mode={} loopback_only=true", ...);` | `println!("ATH_API_OK http://{bind_addr} mode={} loopback_only=true", ...);` | In thông điệp sẵn sàng chuẩn ATH Bot. |
| 36 | `06_ma_van_hanh/engine/src/paper_runner.rs` | Dòng 422 | `format!("argx-paper-runner-{}", ...)` | `format!("ath-paper-runner-{}", ...)` | Tên thư mục tạm. |
| 37 | `06_ma_van_hanh/engine/src/kill_switch.rs` | Dòng 233 | `format!("argx-killswitch-{tag}-{}", ...)` | `format!("ath-killswitch-{tag}-{}", ...)` | Tên thư mục tạm. |
| 38 | `06_ma_van_hanh/engine/tests/backtest_year_1d.rs` | Dòng 94 | `concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env")` | Kiểm tra tồn tại `ath_bot/.env` hoặc giữ fallback `argx/.env` | Tránh gãy harness test. |
| 39 | `06_ma_van_hanh/engine/tests/backtest_report.rs` | Dòng 54 | `concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env")` | Kiểm tra tồn tại `ath_bot/.env` hoặc giữ fallback `argx/.env` | Tránh gãy test. |

---

### 4.3. Các tệp gốc, tài liệu và kịch bản (Root Files & Docs)

| # | Tệp | Vị trí / Dòng | Chuỗi hiện tại | Chuỗi thay thế | Mục đích & Rủi ro |
|---|---|---|---|---|---|
| 40 | `README_AGENT.md` | Dòng 1 | `# GÓI KIỂM CHỨNG ĐỘC LẬP — ARG-X` | `# GÓI KIỂM CHỨNG ĐỘC LẬP — ATH BOT` | Cập nhật tiêu đề tài liệu bàn giao. |
| 41 | `RUNBOOK_CHAY_THAT.md` | Dòng 24-26, 48, 50, 68 | `argx/.env`, `ARGX_BT_*` | Cập nhật hướng dẫn sang `ATH Bot`, ghi rõ hỗ trợ cả `ATH_BT_*` lẫn `ARGX_BT_*` | Đồng bộ runbook. |
| 42 | `verify_from_csv.py` | Dòng 2 | `KIỂM CHỨNG ĐỘC LẬP số liệu backtest ARG-X` | `KIỂM CHỨNG ĐỘC LẬP số liệu backtest ATH BOT` | Docstring script kiểm tra độc lập. |
| 43 | `PROMPT_ARGON.md` | Toàn bộ tệp | `ARG-X`, `ARGON` | `ATH Bot` (cập nhật prompt mẫu) | Đồng bộ prompt hỗ trợ. |
| 44 | `PROMPT_THEM_4_VAI_tuy_chon.md` | Dòng 14 | `gói "ARG-X"` | `gói "ATH Bot"` | Đồng bộ prompt đánh giá 4 vai. |
| 45 | `05_spec/ARG-X_v5_1-R3-Local-Edition.md` | Tiêu đề đầu file | Header đặc tả | Bổ sung phụ chú đổi tên thương hiệu sang ATH Bot | Giữ nguyên nội dung kỹ thuật cốt lõi. |
| 46 | `01_bao_cao/*.md` (12 tệp) | Dòng đầu các tệp | `# BACKTEST REPORT — ARG-X` | `# BACKTEST REPORT — ATH BOT` | Đồng bộ tiêu đề báo cáo. |

---

### 4.4. Thư mục cấu hình: `argx/` vs `ath_bot/`

Trong `bot_ban_moi/`, cấu hình runtime nằm ở:
- `bot_ban_moi/argx/.env`
- `bot_ban_moi/05_spec/argx/.env.example`
- `bot_ban_moi/05_spec/argx.env.example`

**Chiến lược xử lý tối ưu**:
1. Tạo thư mục `bot_ban_moi/ath_bot/` và sao chép `.env` sang `bot_ban_moi/ath_bot/.env`.
2. Tạo bản sao mẫu `bot_ban_moi/05_spec/ath_bot/.env.example`.
3. Trong mã Rust (`api/src/main.rs`) và Go (`internal/paths/paths.go`), ưu tiên đọc `ath_bot/.env`, nếu không thấy thì đọc `argx/.env`.
4. Giữ thư mục `argx/` hiện tại như một fallback backward-compatible (hoặc symlink) để đảm bảo các harness test và runbook cũ không bao giờ bị lỗi `file not found`.

---

## 5. BẢNG BĂM `MANIFEST.sha256` & QUY TRÌNH TÍNH TOÁN LẠI

### 5.1. Cấu trúc chuẩn của `MANIFEST.sha256`
Tệp `MANIFEST.sha256` sử dụng định dạng 4 cột phân cách bằng ký tự TAB (`\t`):
```tsv
<sha256_hex>\t<kich_thuoc_bytes>\t<so_dong_newline>\t<duong_dan_tuong_doi>
```
Kèm 3 dòng header đầu tệp:
```tsv
# MANIFEST.sha256 — ATH Bot agent-pack; tao <TIMESTAMP>; <COUNT> tep; <TOTAL_BYTES> bytes (<SIZE_MIB> MiB)
# dinh dang cac dong du lieu: sha256<TAB>kich_thuoc_byte<TAB>so_dong_n<TAB>duong_dan_tuong_doi
# 'so_dong' = so byte '\n' (tuong duong `wc -l`); voi tep NHI PHAN (.png) con so nay vo nghia.
```

### 5.2. Script Python tự động tái tạo `MANIFEST.sha256` chuẩn xác 100%
Khi thực hiện đổi tên, implementer chỉ cần chạy đoạn mã Python chuẩn hóa sau đây từ thư mục `bot_ban_moi`:

```python
#!/usr/bin/env python3
"""update_manifest.py — Tự động cập nhật MANIFEST.sha256 cho ATH Bot."""

import datetime
import hashlib
import os
import sys

EXCLUDED_DIRS = {".git", "target", "node_modules", "dist", ".gemini", ".agents"}
EXCLUDED_FILES = {"MANIFEST.sha256", "update_manifest.py"}


def count_newlines(file_path):
  try:
    with open(file_path, "rb") as f:
      return f.read().count(b"\n")
  except Exception:
    return 0


def get_sha256_and_size(file_path):
  h = hashlib.sha256()
  size = 0
  with open(file_path, "rb") as f:
    while chunk := f.read(65536):
      h.update(chunk)
      size += len(chunk)
  return h.hexdigest(), size


def generate_manifest(root_dir):
  entries = []
  total_bytes = 0

  for dirpath, dirnames, filenames in os.walk(root_dir):
    # Loại bỏ thư mục loại trừ
    dirnames[:] = [
        d
        for d in dirnames
        if d not in EXCLUDED_DIRS and not d.startswith(".tmp")
    ]

    for fname in filenames:
      if fname in EXCLUDED_FILES:
        continue
      full_path = os.path.join(dirpath, fname)
      rel_path = os.path.relpath(full_path, root_dir).replace("\\", "/")

      sha256_hex, size = get_sha256_and_size(full_path)
      newlines = count_newlines(full_path)
      total_bytes += size
      entries.append((rel_path, sha256_hex, size, newlines))

  # Sắp xếp danh sách tệp theo thứ tự từ điển
  entries.sort(key=lambda x: x[0])

  now_str = datetime.datetime.now(datetime.timezone.utc).strftime(
      "%Y-%m-%d %H:%M:%S"
  )
  mib = total_bytes / (1024 * 1024)

  manifest_lines = [
      f"# MANIFEST.sha256 — ATH Bot agent-pack; tao {now_str}; {len(entries)}"
      f" tep; {total_bytes} bytes ({mib:.2f} MiB)",
      (
          "# dinh dang cac dong du lieu:"
          " sha256<TAB>kich_thuoc_byte<TAB>so_dong_n<TAB>duong_dan_tuong_doi"
      ),
      (
          "# 'so_dong' = so byte '\\n' (tuong duong `wc -l`); voi tep NHI PHAN"
          " (.png) con so nay vo nghia."
      ),
  ]

  for rel_path, sha, size, nl in entries:
    manifest_lines.append(f"{sha}\t{size}\t{nl}\t{rel_path}")

  manifest_path = os.path.join(root_dir, "MANIFEST.sha256")
  with open(manifest_path, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(manifest_lines) + "\n")

  print(
      f"✅ Đã tạo lại MANIFEST.sha256 thành công: {len(entries)} tệp,"
      f" {total_bytes} bytes"
  )


if __name__ == "__main__":
  root = sys.argv[1] if len(sys.argv) > 1 else "."
  generate_manifest(root)
```

---

## 6. QUY TRÌNH XÁC MINH & KIỂM THỬ SAU ĐỔI TÊN (VERIFICATION PROTOCOL)

Sau khi implementer thực hiện đổi tên, PHẢI chạy lần lượt các bước kiểm thử độc lập sau để chứng minh 100% tính nguyên vẹn:

### Bước 1: Kiểm tra biên dịch & Workspace Rust
Cần thêm thư mục `self-contained` của GCC vào PATH để Rust GNU linker hoạt động:
```powershell
$rustBin = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$rustBin;$env:PATH"
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
cargo check --workspace
```
*Tiêu chí đạt*: Exit code 0, không có lỗi biên dịch.

### Bước 2: Chạy Smoke Test Harness Rust
```powershell
$rustBin = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$rustBin;$env:PATH"
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
cargo test --test backtest_year_1d '--' --nocapture
```
*Tiêu chí đạt*: `test result: ok. 1 passed; 0 failed`.

### Bước 3: Chạy Kiểm thử Go Shell
Thêm đường dẫn Go toolchain vào PATH:
```powershell
$env:PATH = "C:\Users\Admin\go-toolchain\go\bin;$env:PATH"
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
go test ./internal/botstate ./internal/dashurl ./internal/envfile ./internal/keys ./internal/paths ./internal/settings
```
*Tiêu chí đạt*: Tất cả package logic core đều `ok`.

### Bước 4: Kiểm tra Số liệu Độc lập bằng Python
```powershell
$env:PYTHONIOENCODING = "utf-8"
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
python verify_from_csv.py
```
*Tiêu chí đạt*: Exit code 0, in đủ 5 tệp CSV và bảng xếp hạng, không có crash.

### Bước 5: Kiểm tra Toàn vẹn Checksum
Chạy script kiểm tra xem mọi tệp có khớp `MANIFEST.sha256`:
```powershell
$env:PYTHONIOENCODING = "utf-8"
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
python -c "
import hashlib
for line in open('MANIFEST.sha256', encoding='utf-8'):
    if line.startswith('#') or not line.strip(): continue
    sha, sz, nl, p = line.strip().split('\t')
    with open(p, 'rb') as f:
        real_sha = hashlib.sha256(f.read()).hexdigest()
    assert sha == real_sha, f'Lệch hash: {p}'
print('✅ 100% tệp khớp chính xác mã băm MANIFEST.sha256!')
"
```
*Tiêu chí đạt*: In dòng thông báo thành công `100% tệp khớp chính xác mã băm`.

---

## 7. KẾT LUẬN & CHUYỂN GIAO (HANDOFF SUMMARY)

Kế hoạch kiểm kê trên đã hoàn tất khảo sát toàn diện mọi khía cạnh của việc đổi tên sang **ATH Bot**:
1. Đã lập danh mục chi tiết 46+ mục tiêu đổi tên từ Dashboard, Rust Engine/API, Go Shell, tài liệu cho tới script kiểm tra.
2. Đã đưa ra kết luận dứt khoát về thư mục gốc: **Giữ nguyên `bot_ban_moi/`** là lựa chọn an toàn tuyệt đối, tránh hoàn toàn rủi ro khóa file và đứt gãy môi trường trên Windows.
3. Đã cung cấp cơ chế tương thích ngược (fallback) cho mọi biến môi trường và đường dẫn cấu hình để đảm bảo không gãy bất kỳ bài kiểm thử nào.
4. Đã sẵn sàng script cập nhật lại `MANIFEST.sha256` chuẩn định dạng ban đầu.
5. Sẵn sàng bàn giao cho Agent Thực thi (Implementer / Worker) để tiến hành áp dụng.
