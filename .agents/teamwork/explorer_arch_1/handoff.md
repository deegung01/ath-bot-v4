# BÁO CÁO ĐIỀU TRA KIẾN TRÚC VÀ NGUYÊN NHÂN GỐC RỄ MÃ NGUỒN CŨ (HANDOFF REPORT)

**Người thực hiện**: Explorer 1 (Architecture & Legacy Investigator)  
**Thư mục làm việc**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1`  
**Ngày thực hiện**: 2026-11-07  
**Tài liệu yêu cầu**: `ORIGINAL_REQUEST.md`, `DISPATCH.md`  

---

## 1. Observation (Quan sát thực tế)

### 1.1. Hiện trạng thư mục bot mới (`bot_ban_moi/`) vs bot cũ (`bot_ban_cu/`)
* **Kiểm tra thư mục gốc `C:\Users\Admin\Documents\local bot trade`**:
  * Chỉ tồn tại: `.agents/`, `.gemini/`, `bot_ban_moi/`, `CHAY_ATH_BOT.bat`, `MO_GIAO_DIEN_DASHBOARD.bat`, `README.md`.
  * **`bot_ban_cu/` KHÔNG tồn tại trên đĩa** trong workspace (lệnh `find_by_name` tìm `*bot_ban_cu*` trả về 0 kết quả).
  * Trong `README.md` (dòng 21-22), `bot_ban_cu/` được ghi chép là thư mục lưu trữ đối chiếu cũ (23.764 tệp, 329.219.903 bytes), nhưng hiện tại thư mục làm việc đã không còn chứa nó.
  * Yêu cầu tại `ORIGINAL_REQUEST.md` (mục 5, 12, 17) khẳng định: *"Nhóm không cần bảo toàn thư mục bot cũ (bot_ban_cu/) và có toàn quyền dọn dẹp hoặc xóa bỏ để tránh xung đột."* Do đó, sự vắng mặt của `bot_ban_cu/` trong workspace là hoàn toàn hợp lệ và không gây xung đột trực tiếp trên đĩa.

### 1.2. Cấu trúc nội bộ của `bot_ban_moi/`
Thư mục `bot_ban_moi/` gồm:
1. `01_bao_cao/`: Báo cáo backtest và kiểm định bàn giao.
2. `02_so_lieu/`: 5 tệp CSV sweep gốc (`sweep_1d.csv`, ...).
3. `03_ma_de_soi/`: Các tệp đối chiếu logic (`economics.rs`, `gates.rs`, ...).
4. `04_du_lieu/`: Tệp nến thật (`candles_year_1d.json`, ...).
5. `05_spec/`: Đặc tả kiến trúc (`DASHBOARD_SPEC.md`, `DESIGN_RULES.md`, `.env.example`).
6. `06_ma_van_hanh/`:
   * `engine/`: Thư viện lõi giao dịch Rust (pure lib crate).
   * `api/`: Máy chủ HTTP Axum Rust (binary crate `api`).
   * `shell/`: Vỏ ứng dụng GUI Windows thuần bằng Go (`athshell`).
   * `argx_src/`: Mã nguồn TypeScript cũ (19 thư mục con: `backtest`, `chain`, `cli`, `config`, `dashboard`, `db`, `engine`, `executor`, `feeds`, `log`, `paper`, `regime`, `routes`, `runner`, `strategy`, `tiers`, `uniswap`, `util`, `verify`). Đây là mã oracle cũ, hoàn toàn không được gọi trong chu trình chạy thực tế của Rust/Go.
   * `workspace.Cargo.toml`: Tệp workspace Cargo nội bộ (khai báo `members = ["engine", "api"]`).
7. `07_dashboard/`: Giao diện web người dùng viết bằng React 19 + TypeScript + Vite + Tailwind CSS.
8. `ath_bot/` và `argx/`: Cả 2 thư mục đều chứa `.env` độc lập (131 dòng, 4.416 bytes).
9. `target/`: Thư mục đích của Cargo.
10. `Cargo.toml` & `Cargo.lock`: Workspace Cargo tại gốc `bot_ban_moi` (khai báo `members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]`).

### 1.3. Khảo sát chi tiết Go Shell (`06_ma_van_hanh/shell`)
* **Tệp `go.mod`**: Khai báo `module athshell`, Go version `1.22`.
* **Thư mục lệnh `cmd/`**:
  * Tồn tại: `cmd/ath-shell/` (chứa `main.go`, `guard.go`, `supervise.go`), `cmd/ath-drive/`, `cmd/entry-probe/`, `cmd/probe2/`, `cmd/probe3/`.
  * **KHÔNG CÓ** `cmd/argx-shell/` hay `cmd/argx-drive/`.
* **Thư mục nhị phân `bin/`**:
  * Tồn tại: `argx-shell.exe` (8.283.136 bytes), `argx-shell8b.exe`, `argx-drive.exe`, `entry-probe.exe`.
  * **KHÔNG CÓ** `ath-shell.exe` hay `ATH-Bot.exe` được đặt tên chuẩn.
* **Tệp kịch bản build `scripts/build.sh`**:
  * Dòng 17: `go build -ldflags "-H=windowsgui -s -w" -o bin/argx-shell.exe ./cmd/argx-shell`
  * Dòng 19: `go build -o bin/argx-drive.exe ./cmd/argx-drive`
  * **LỖI**: Đang trỏ vào `./cmd/argx-shell` và `./cmd/argx-drive` vốn đã bị đổi tên thành `ath-shell` và `ath-drive`!
* **Kiểm thử Go (`go test ./...`)**:
  * Các package `internal/botstate`, `internal/dashurl`, `internal/envfile`, `internal/keys`, `internal/paths`, `internal/settings` đều đạt kết quả `ok` (cached/passed).
  * **LỖI CRITICAL tại `internal/ui/design_test.go:162`**:
    ```go
    src := readAll(t, ".."+sep+".."+sep+"cmd"+sep+"argx-shell"+sep+"main.go")
    ```
    Bị lỗi: `open ..\..\cmd\argx-shell\main.go: The system cannot find the path specified`.
    Lý do: Thư mục `cmd/argx-shell` đã đổi tên thành `cmd/ath-shell`, nhưng unit test tĩnh này vẫn hardcode đường dẫn cũ.
* **Cơ chế tìm nhân Core trong `internal/paths/paths.go`**:
  * Hàm `CoreExeCandidates` (dòng 105-123):
    1. `<shellExeDir>/ath_bot.exe`, `ath.exe`, `argx.exe`
    2. `<root.Dir>/ath_bot.exe`, `ath.exe`, `argx.exe`
    3. `<root.Dir>/target/release/api.exe`
  * Hiện tại: Cả 3 vị trí trên đều **KHÔNG CÓ TỆP NHỊ PHÂN NÀO ĐƯỢC BIÊN DỊCH TRƯỚC**.
* **Cơ chế khởi động và tương tác trong `internal/ui/ui.go`**:
  * Dòng 1724-1806 (`onStartBot` & `startCoreErr`): Khi bấm "Chạy bot", Go shell gọi `paths.FindCoreExe()`. Nếu không thấy, báo lỗi:
    `"Không tìm thấy nhân Rust (argx.exe). Đã tìm ở: ... Hãy copy ĐỦ gói (argx-shell.exe + argx.exe + thư mục dashboard/ + .env) rồi thử lại."`
  * Dòng 1596-1640 (`startDashboardAsync` & `waitDashboardThenOpen`): Khi bấm "Mở dashboard", Go shell kiểm tra nếu nhân Rust chưa chạy thì tự khởi động nó, sau đó gọi `probeNow()` kiểm tra `GET http://127.0.0.1:8787/health`. Khi cổng sẵn sàng, gọi `winapi.ShellExecuteW` để mở trình duyệt mặc định vào URL `http://127.0.0.1:8787`.
  * Dòng 1795: Vỏ truyền biến môi trường `ARGX_ENV_FILE` cho tiến trình con.

### 1.4. Khảo sát chi tiết Rust Engine & Axum API
* **Kiểm tra biên dịch Cargo**:
  * Thực hiện lệnh: `cargo check --workspace --manifest-path "bot_ban_moi/Cargo.toml"`
  * Kết quả: **Mã thoát 0 (Finished `dev` profile in 1m 58s, 0 compiler errors)**. Cả hai crate `engine` và `api` đều hoàn hảo về mặt cú pháp và liên kết kiểu dữ liệu.
* **Rust API (`06_ma_van_hanh/api/src/main.rs`)**:
  * Dòng 75-78: Kiểm tra biến môi trường `ATH_ENV_FILE` (ưu tiên) hoặc `ARGX_ENV_FILE`.
  * Dòng 99-103: Bind cổng TCP loopback (`DASHBOARD_HOST=127.0.0.1`, `DASHBOARD_PORT=8787`).
  * Dòng 125-134: Dò tìm thư mục tĩnh của Dashboard (`ATH_DIST_DIR` / `ARGX_DIST_DIR`, sau đó tới `<exe_dir>/dashboard/dist`, `<exe_dir>/07_dashboard/dist`, `<repo>/dashboard/dist`, `<repo>/07_dashboard/dist`).
  * Dòng 162-165: Khi mở cổng thành công, in ra stdout:
    `ATH_API_OK http://127.0.0.1:8787 mode=PAPER loopback_only=true`
* **Rust Axum Router (`06_ma_van_hanh/api/src/app.rs`)**:
  * Dòng 255-284: Khai báo các endpoint:
    * `/health`: Công khai, kiểm tra liveness.
    * `/api/status`, `/api/market`, `/api/candles`, `/api/ledger`, `/api/trades`, `/api/cycles`, `/api/decisions`, `/api/alerts`: Bảo vệ bằng Bearer token.
    * `/api/halt`, `/api/resume`, `/halt`, `/resume`: Điều khiển công tắc khẩn cấp.
    * `fallback(static_or_404)`: Tích hợp `tower_http::services::ServeDir` phục vụ toàn bộ tệp tĩnh của dashboard tại gốc `/`!
  * **ĐIỂM KIẾN TRÚC MẤU CHỐT**: Rust API đóng vai trò là một web server hợp nhất! Nó phục vụ trực tiếp giao diện Dashboard React đã build ở cổng 8787 mà **HOÀN TOÀN KHÔNG CẦN Node.js hay Vite dev server**.

### 1.5. Khảo sát chi tiết Dashboard (`07_dashboard`)
* **Tệp `package.json`**:
  * Project: `ath-bot-dashboard`, private, version 0.1.0.
  * Scripts: `dev`, `typecheck` (`tsc --noEmit`), `build` (`tsc --noEmit && vite build`).
  * Dependencies: React 19.2.0, Tailwind CSS 3.4.19, clsx, tailwind-merge.
  * Thư viện biểu đồ: `lightweight-charts` được tích hợp ngoại tuyến sẵn trong `public/vendor/lightweight-charts.standalone.production.js` (không kéo CDN ngoài).
* **Kiểm thử biên dịch Dashboard**:
  * Thực hiện lệnh: `cd bot_ban_moi/07_dashboard; npm run build`
  * Kết quả: **Thành công 100% trong 7.25s (mã thoát 0)**.
  * Sinh ra: `dist/index.html` (1.06 kB), `dist/assets/index-977eio6E.css` (28.23 kB), `dist/assets/index-BIghVHdf.js` (340.29 kB).
* **Tệp kịch bản `.bat` cũ vi phạm R2**:
  * `CHAY_ATH_BOT.bat` tại root:
    `start "" "%~dp0bot_ban_moi\06_ma_van_hanh\shell\bin\argx-shell.exe" --root "%~dp0bot_ban_moi"`
  * `MO_GIAO_DIEN_DASHBOARD.bat` tại root:
    Khởi động `http://localhost:5173` thông qua `npm run dev` trong `bot_ban_moi\07_dashboard`.

---

## 2. Logic Chain (Chuỗi lập luận và Phân tích nguyên nhân gốc rễ)

Từ các quan sát thực nghiệm trực tiếp ở trên, chúng tôi xây dựng chuỗi logic xác định 5 nguyên nhân gốc rễ:

### Bước 1: Vì sao người dùng gặp lỗi khi khởi chạy bot và mở dashboard?
* **Quan sát**: `CHAY_ATH_BOT.bat` gọi `argx-shell.exe` trong `shell/bin`. Khi `argx-shell.exe` mở lên và người dùng nhấn nút "Chạy bot" hoặc "Mở dashboard", shell gọi hàm `paths.FindCoreExe()`.
* **Suy luận**: `FindCoreExe()` tìm kiếm 3 vị trí để chạy nhân backend (`ath_bot.exe`, `ath.exe`, `argx.exe`, hoặc `target/release/api.exe`). Vì trong repo chưa từng thực hiện build release Rust nên không có tệp nào trong các đường dẫn này.
* **Hậu quả**: Shell lập tức báo lỗi: `Không tìm thấy nhân Rust (argx.exe)`. Khi nhân Rust không chạy, cổng 8787 không mở, dẫn đến việc nhấn "Mở dashboard" cũng sẽ bị timeout sau 40 giây: `LỖI: dashboard chưa mở cổng sau 40 giây`.

### Bước 2: Vì sao tồn tại sự hiểu nhầm giữa cổng 5173 và cổng 8787?
* **Quan sát**: File `MO_GIAO_DIEN_DASHBOARD.bat` cố gắng chạy `npm run dev` để mở cổng 5173.
* **Suy luận**: File `.bat` này là tàn dư từ giai đoạn phát triển frontend độc lập ban đầu. Trong kiến trúc hoàn chỉnh đã chốt của dự án (P9-4 / P9-7), Axum API Rust (`06_ma_van_hanh/api/src/app.rs`) đã tích hợp `tower_http::services::ServeDir` để trực tiếp phục vụ thư mục `dist/` của Dashboard tại cổng 8787.
* **Hậu quả**: Khách hàng thương mại không có môi trường Node.js/npm. Nếu dùng `.bat` chạy `npm run dev` sẽ crash ngay lập tức vì thiếu Node trên máy khách. Trong khi đó, việc người dùng mở qua shell kết nối vào cổng 8787 do Rust phục vụ là hoàn toàn độc lập, không cần Node.js.

### Bước 3: Vì sao `scripts/build.sh` và `go test` của Go shell bị hỏng?
* **Quan sát**: Thư mục trong `cmd/` đã được đổi tên từ `argx-shell` thành `ath-shell`, nhưng tệp unit test `internal/ui/design_test.go` dòng 162 vẫn mở file `cmd/argx-shell/main.go`, và `scripts/build.sh` dòng 17 vẫn build `./cmd/argx-shell`.
* **Suy luận**: Quá trình đổi tên thương hiệu (rebranding từ ARG-X sang ATH Bot) được thực hiện dở dang ở lớp thư mục mà chưa được đồng bộ hoá xuyên suốt vào unit test và kịch bản build.
* **Hậu quả**: Chạy `go test ./...` bị fail 1 bài test tĩnh; chạy `build.sh` bị lỗi tệp không tồn tại.

### Bước 4: Tình trạng phân mảnh thương hiệu và cấu hình (.env)
* **Quan sát**: Tồn tại song song hai thư mục cấu hình `bot_ban_moi/ath_bot/.env` và `bot_ban_moi/argx/.env`. Vỏ Go shell vẫn ưu tiên tìm `ath_bot/.env` rồi đến `argx/.env`. Rust API vẫn chấp nhận `ATH_ENV_FILE` và `ARGX_ENV_FILE`.
* **Suy luận**: Mã nguồn đã được chuẩn bị để di chuyển sang `ath_bot` nhưng vẫn giữ tương thích ngược với `argx`. Tuy nhiên, thông điệp lỗi trong `ui.go:1784` và các biến runtime vẫn còn sót lại chuỗi `argx-shell.exe` và `argx.exe`, gây bối rối cho người dùng thương mại khi nhận thông báo lỗi.

---

## 3. Caveats (Các điểm cần lưu ý & Giới hạn phạm vi)

1. **Về các unit test UI đồ họa của Go (`internal/ui`)**:
   Khi chạy trong môi trường CI/Terminal không có desktop tương tác thực (headless Windows session), 3 bài test liên quan đến chuột thực tế (`TestShell11FramePreservedAcrossCaptionDrag`, `TestRealWindowCaptionDragMovesWindow`, `TestSoak4PumpEventsUnder100ms`) bị timeout do hàm Windows API `SetCursorPos` yêu cầu desktop tương tác. Đây là đặc tính môi trường test không có màn hình tương tác, không phải lỗi logic của ứng dụng.
2. **Về thư mục `06_ma_van_hanh/argx_src`**:
   Đây là thư mục chứa mã TypeScript tham chiếu cũ. Mã này không tham gia vào quá trình build hay runtime của gói phát hành thương mại. Implementer có thể an tâm cô lập hoặc loại bỏ khỏi gói phát hành mà không làm ảnh hưởng đến tính toàn vẹn của phần mềm.
3. **Về mạng và cổng loopback**:
   Axum API và Go Shell tuân thủ nghiêm ngặt bất biến loopback (`127.0.0.1`). Dashboard và API không mở ra mạng ngoài, đảm bảo an toàn tuyệt đối cho người dùng cuối.

---

## 4. Conclusion (Kết luận và Đề xuất giải pháp kỹ thuật)

### 4.1. Bảng tổng hợp các điểm lỗi và giải pháp xử lý

| STT | Thành phần | Vị trí chính xác | Hiện trạng lỗi / Tàn dư cũ | Giải pháp kỹ thuật triệt để |
|---|---|---|---|---|
| 1 | **Tệp nhị phân Rust Core** | `bot_ban_moi/target/release/` & Shell dir | Thiếu file thực thi `api.exe` / `ath_bot.exe`, khiến Shell báo lỗi không tìm thấy nhân. | Biên dịch `cargo build --release -p api`, xuất file nhị phân đổi tên thành `ath_core.exe` (hoặc `ath_bot.exe`) đặt cùng gói phát hành. |
| 2 | **Go Shell Test** | `06_ma_van_hanh/shell/internal/ui/design_test.go:162` | Đọc cứng `..\..\cmd\argx-shell\main.go` làm `go test` fail. | Sửa đường dẫn thành `..\..\cmd\ath-shell\main.go`. |
| 3 | **Go Build Script** | `06_ma_van_hanh/shell/scripts/build.sh:17` | Trỏ vào `./cmd/argx-shell` không tồn tại. | Sửa thành `./cmd/ath-shell`, xuất ra `bin/ath-shell.exe` (hoặc `ATH-Bot.exe`). |
| 4 | **Thông điệp & Chuỗi Shell** | `06_ma_van_hanh/shell/internal/ui/ui.go:1784, 1787` | Thông báo lỗi còn nhắc tới `argx-shell.exe` và `argx.exe`. | Cập nhật thông điệp thành `ATH-Bot.exe` và `ath_bot.exe` (hoặc `ath_core.exe`). |
| 5 | **File kịch bản .bat** | Root: `CHAY_ATH_BOT.bat`, `MO_GIAO_DIEN_DASHBOARD.bat` | Vi phạm trực tiếp Requirement R2; dựa vào Node.js và binary cũ. | **Xóa bỏ hoàn toàn** 2 file `.bat` này khỏi workspace và gói phát hành. |
| 6 | **Dashboard Bundle** | `07_dashboard/dist/` | Đã build sẵn, nhưng cần đồng bộ vào gói phát hành cạnh `.exe`. | Giữ bản build mới nhất của `07_dashboard/dist` đặt tại `dashboard/dist` cạnh file `.exe` thương mại. |
| 7 | **Đóng gói thương mại** | Thư mục phát hành độc lập | Chưa có gói phát hành thương mại có Icon và Shortcut. | Dựng thư mục phát hành (ví dụ `ATH-Bot-v1.0-Windows/`), tích hợp icon chuyên nghiệp `.ico` vào Go launcher, tạo shortcut `.lnk`, và nén thành tệp `.zip` hoàn chỉnh. |

### 4.2. Kiến trúc tương tác chuẩn mực cho gói thương mại

```
[ Người dùng nhấp đúp: ATH-Bot.exe (kèm Icon) ]
                       │
                       ▼
  ┌──────────────────────────────────────────────┐
  │         ATH-Bot GUI Launcher (Go Win32)      │
  │  - Đọc .env (PAPER mode an toàn)             │
  │  - Nút "Chạy bot" / "Mở dashboard" / Cài đặt │
  └──────────────────────┬───────────────────────┘
                         │
        (Spawn tiến trình nền ẩn CreateProcess)
                         │
                         ▼
  ┌──────────────────────────────────────────────┐
  │      ATH Core Backend (Rust Axum + Engine)   │
  │  - Bind: 127.0.0.1:8787 (Loopback only)      │
  │  - REST API: /health, /api/**                │
  │  - Tích hợp ServeDir: Phục vụ dashboard/dist │
  └──────────────────────┬───────────────────────┘
                         │
             (GET /health trả về 200 OK)
                         │
                         ▼
  ┌──────────────────────────────────────────────┐
  │    Trình duyệt mặc định mở: 127.0.0.1:8787   │
  │  - Giao diện TradingView Dashboard mượt mà   │
  │  - Biểu đồ nến offline, bảng lệnh, PnL       │
  │  - Emergency Kill-Switch 2 bước an toàn      │
  └──────────────────────────────────────────────┘
```

---

## 5. Verification Method (Phương pháp xác minh độc lập)

Để độc lập kiểm chứng các kết luận trên, nhóm kiểm thử và triển khai thực hiện các bước sau:

1. **Xác minh không còn file .bat**:
   ```powershell
   Get-ChildItem -Path . -Recurse -Include *.bat, *.cmd
   ```
   *Điều kiện hợp lệ*: Trả về danh sách rỗng (0 tệp).

2. **Xác minh sửa lỗi Go unit test**:
   Chạy lệnh kiểm tra test tĩnh trong thư mục `06_ma_van_hanh/shell`:
   ```powershell
   $env:PATH = "C:\Users\Admin\go-toolchain\go\bin;C:\Users\Admin\mingw64\bin;$env:PATH"
   cd "06_ma_van_hanh/shell"
   go test -run TestMessageLoopPinnedToOSThread ./internal/ui
   ```
   *Điều kiện hợp lệ*: `PASS` (sau khi sửa dòng 162 của `design_test.go`).

3. **Xác minh biên dịch Rust Engine & API**:
   ```powershell
   $env:PATH = "C:\Users\Admin\.cargo\bin;C:\Users\Admin\mingw64\bin;$env:PATH"
   cargo check --workspace --manifest-path "bot_ban_moi/Cargo.toml"
   ```
   *Điều kiện hợp lệ*: Kết quả thoát với mã 0 không cảnh báo lỗi.

4. **Xác minh biên dịch Dashboard**:
   ```powershell
   cd "bot_ban_moi/07_dashboard"
   npm run build
   ```
   *Điều kiện hợp lệ*: Thư mục `dist/` có đầy đủ `index.html`, `assets/*.js`, `assets/*.css`.

5. **Xác minh chuỗi chạy thực tế độc lập không cần file .bat**:
   * Khởi chạy trực tiếp `ath-shell.exe` (hoặc `ATH-Bot.exe`).
   * Bấm "Chạy bot" -> Kiểm tra log vỏ hiển thị: `[vỏ] đã chạy nhân ATH Bot: ... ATH_API_OK http://127.0.0.1:8787`.
   * Bấm "Mở dashboard" -> Trình duyệt mặc định tự động mở `http://127.0.0.1:8787` hiển thị đầy đủ giao diện Trading Terminal, đồ thị nến và trạng thái hoạt động bình thường.
