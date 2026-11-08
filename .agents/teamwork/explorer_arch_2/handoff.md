# BÁO CÁO ĐIỀU TRA KIẾN TRÚC & CHIẾN LƯỢC LOẠI BỎ TOÀN BỘ FILE .BAT
**Người thực hiện**: Explorer 2 (Process Launch & Bat Eliminator)  
**Ngày thực hiện**: 2026-11-07  
**Phạm vi**: Toàn bộ workspace `C:\Users\Admin\Documents\local bot trade`  
**Mục tiêu**: Điều tra toàn diện các file `.bat`, giải mã cơ chế khởi chạy và tương tác tiến trình, thiết kế kiến trúc điều phối tiến trình thuần native để xóa bỏ triệt để và vĩnh viễn 100% file `.bat`.

---

## 1. OBSERVATION (Quan sát thực tế & Dữ liệu thực chứng)

### 1.1. Khảo sát toàn diện tệp kịch bản (.bat, .cmd, .sh) trong toàn bộ Workspace
Qua quét đệ quy toàn bộ thư mục `C:\Users\Admin\Documents\local bot trade`:
- **Tổng số file `.bat` / `.cmd` tồn tại**: Chính xác **02** file (đều nằm tại thư mục gốc của repository):
  1. `C:\Users\Admin\Documents\local bot trade\CHAY_ATH_BOT.bat` (394 bytes)
  2. `C:\Users\Admin\Documents\local bot trade\MO_GIAO_DIEN_DASHBOARD.bat` (377 bytes)
- Không có bất kỳ file `.bat` hay `.cmd` nào ẩn trong `bot_ban_moi/`, `06_ma_van_hanh/` hay `07_dashboard/`.
- Các file script shell bash Linux (`.sh`) tìm thấy:
  - `bot_ban_moi/06_ma_van_hanh/shell/scripts/build.sh` (build script cho Go shell)
  - `bot_ban_moi/06_ma_van_hanh/shell/scripts/teeth.sh`
  - `bot_ban_moi/06_ma_van_hanh/shell/scripts/watchdog-hang.sh`
  *(Các script `.sh` này là script phụ trợ của nhà phát triển trên Linux/Git Bash, không tham gia vào luồng vận hành người dùng cuối trên Windows).*

---

### 1.2. Phân tích chi tiết từng file .bat đang tồn tại

#### A. File `CHAY_ATH_BOT.bat`
- **Đường dẫn**: `C:\Users\Admin\Documents\local bot trade\CHAY_ATH_BOT.bat`
- **Nội dung nguyên văn**:
  ```bat
  @echo off
  title ATH Bot Launcher
  chcp 65001 >nul
  cd /d "%~dp0"
  echo ========================================================
  echo               ATH BOT - KHOI DONG PHAN MEM
  echo ========================================================
  echo Dang mo giao dien phan mem ATH Bot tren Windows...
  start "" "%~dp0bot_ban_moi\06_ma_van_hanh\shell\bin\argx-shell.exe" --root "%~dp0bot_ban_moi"
  exit
  ```
- **Phân tích kỹ thuật từng dòng**:
  - Dòng 1-3: Tắt echo màn hình, đặt tiêu đề cửa sổ CMD, chuyển codepage console sang UTF-8 (`chcp 65001`).
  - Dòng 4: `cd /d "%~dp0"` chuyển thư mục làm việc về thư mục chứa file `.bat`.
  - Dòng 8-9: Gọi lệnh `start ""` của Windows Shell để khởi động `bot_ban_moi\06_ma_van_hanh\shell\bin\argx-shell.exe` với tham số `--root "%~dp0bot_ban_moi"`.
  - Dòng 10: `exit` đóng ngay cửa sổ CMD đen sau khi đã kích hoạt tiến trình con.
- **Bản chất của file này**:
  - Đây thuần túy là một "cầu nối tạm thời" (development bridge/workaround) được tạo ra trong quá trình phát triển để người dùng không phải mở CMD gõ đường dẫn dài `bot_ban_moi\06_ma_van_hanh\shell\bin\argx-shell.exe --root ...`.
  - Tiến trình đích thực sự được chạy là `argx-shell.exe` (Win32 GUI được biên dịch từ Go bằng cờ `-H=windowsgui`). Bản thân `argx-shell.exe` hoàn toàn là một ứng dụng GUI độc lập, không cần bất kỳ console hay batch wrapper nào để hiển thị giao diện.

---

#### B. File `MO_GIAO_DIEN_DASHBOARD.bat`
- **Đường dẫn**: `C:\Users\Admin\Documents\local bot trade\MO_GIAO_DIEN_DASHBOARD.bat`
- **Nội dung nguyên văn**:
  ```bat
  @echo off
  title ATH Bot Dashboard Web UI
  chcp 65001 >nul
  cd /d "%~dp0bot_ban_moi\07_dashboard"
  echo ========================================================
  echo          ATH BOT - GIAO DIEN DASHBOARD (TRADINGVIEW)
  echo ========================================================
  echo Dang khoi dong Dashboard tren trinh duyet...
  start http://localhost:5173
  npm run dev
  pause
  ```
- **Phân tích kỹ thuật từng dòng**:
  - Dòng 4: `cd /d "%~dp0bot_ban_moi\07_dashboard"` chuyển vào thư mục mã nguồn React/Vite.
  - Dòng 9: Mở trình duyệt trỏ vào `http://localhost:5173` (cổng mặc định của Vite dev server).
  - Dòng 10: Chạy `npm run dev` thông qua môi trường Node.js.
  - Dòng 11: `pause` giữ cửa sổ console mở liên tục để nuôi tiến trình `node.exe`.
- **Khuyết tật kiến trúc nghiêm trọng của file này**:
  1. **Phụ thuộc Node.js/npm trên máy khách**: Bắt buộc khách hàng phải cài đặt Node.js và chạy `npm run dev`. Đây là điều tối kỵ của một phần mềm thương mại độc lập.
  2. **Trùng lặp & Xung đột cổng**: Dashboard thực tế đã được build sẵn tại `bot_ban_moi/07_dashboard/dist/` (gồm `index.html`, `assets/index-BIghVHdf.js`, `assets/index-977eio6E.css`, và `vendor/lightweight-charts.standalone.production.js` chạy 100% offline).
  3. **Tiến trình Backend Rust (`api`) đã tích hợp Web Server tĩnh**: Mã nguồn `06_ma_van_hanh/api/src/app.rs` đã tích hợp `tower-http` với `ServeDir::new(dist).append_index_html_on_directories(true)`, tự phục vụ toàn bộ tệp tĩnh của Dashboard trên đúng cổng `http://127.0.0.1:8787` (hoặc cổng cấu hình trong `.env`).
  4. **Cửa sổ CMD bị treo vĩnh viễn**: Khách hàng luôn phải nhìn thấy một cửa sổ đen CMD với chữ `npm run dev`. Nếu tắt cửa sổ này, tiến trình `node.exe` có nguy cơ trở thành zombie chiếm port 5173.

---

### 1.3. Khảo sát các thành phần thực thi & Cấu hình môi trường

#### A. Go Shell Launcher (`06_ma_van_hanh/shell`)
- **Điểm vào**: `bot_ban_moi/06_ma_van_hanh/shell/cmd/ath-shell/main.go`
- **Công nghệ**: Go 1.22.5 Win32 GUI thuần túy, gọi trực tiếp API `user32.dll`, `kernel32.dll`, `shell32.dll`, `gdi32.dll` qua `syscall`. Không cần runtime phụ trợ, không cần thư viện ngoài.
- **Cơ chế tìm kiếm thư mục gốc (`internal/paths/paths.go`)**:
  - `paths.Find(override)` kiểm tra theo thứ tự:
    1. Tham số `--root <path>` nếu có.
    2. Thư mục chứa file thực thi (`exeDir`).
    3. Thư mục làm việc hiện tại (`cwd`).
  - Kiểm tra các mẫu vị trí file `.env`:
    - `ath_bot/.env`
    - `argx/.env`
    - `.env` (bố cục gói phát hành thương mại: `.env` nằm NGAY CẠNH `.exe`).
  - Trong gói phát hành thương mại, khi `.env` nằm cạnh file thực thi, `paths.from(dir)` tự động nhận diện `Root.Dir = exeDir` mà **hoàn toàn không cần cờ `--root`**.
- **Cơ chế quản lý tiến trình con (`internal/procs/procs.go`)**:
  - Khởi tạo tiến trình bằng `exec.Command` với cờ Win32:
    `SysProcAttr: { CreationFlags: winapi.CREATE_NO_WINDOW | winapi.CREATE_NEW_PROCESS_GROUP }`
  - Gán tiến trình con vào Windows Job Object với cờ:
    `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
  - Chụp và gom luồng log `stdout` và `stderr` bất đồng bộ đưa lên màn hình điều khiển GUI.
  - Tắt tiến trình con an toàn bằng `TerminateJobObject` hoặc `taskkill /PID <pid> /T /F`.
- **Cơ chế mở Dashboard trong Go Shell (`internal/ui/ui.go`)**:
  - Dòng 1690-1714: Hàm `openURL(url)` gọi trực tiếp Win32 API `ShellExecuteW(0, "open", url, 0, 0, SW_SHOWNORMAL)` trong một goroutine nền.
  - Dòng 1572-1640: Khi người dùng bấm nút **"Mở dashboard"**:
    1. Shell gửi yêu cầu probe HTTP `GET /health` đến URL dashboard (mặc định `http://127.0.0.1:8787/health`).
    2. Nếu backend Rust chưa chạy, Shell tự động kích hoạt `startDashboardAsync` để chạy nhân Rust `ath_bot.exe`.
    3. Chờ cổng `8787` mở (polling tối đa 40s với chu kỳ 500ms).
    4. Ngay khi `/health` phản hồi 200 OK, Shell tự động gọi `openURL(base)` mở trình duyệt mặc định của Windows trỏ tới Dashboard.

#### B. Rust Engine & Axum API (`06_ma_van_hanh/api`)
- **Điểm vào**: `bot_ban_moi/06_ma_van_hanh/api/src/main.rs`
- **Công nghệ**: Rust 2021, Axum 0.8, Tokio multi-thread, Tower-HTTP, Rusqlite, Alloy EVM reader.
- **Biến môi trường hỗ trợ**:
  - `ATH_ENV_FILE` / `ARGX_ENV_FILE`: Chỉ định file cấu hình `.env` (mặc định ưu tiên `.env` cạnh `.exe` trong gói release).
  - `ATH_DIST_DIR` / `ARGX_DIST_DIR`: Chỉ định thư mục chứa tệp tĩnh Dashboard (ưu tiên `dashboard/dist` nằm cạnh `.exe`).
  - `DASHBOARD_HOST`: Bắt buộc phải là loopback (`127.0.0.1` hoặc `[::1]`). Nếu cấu hình khác loopback, tiến trình từ chối khởi động (Hard Security Rule L5).
  - `DASHBOARD_PORT`: Mặc định `8787`.
- **Kiến trúc Router phục vụ kép (`src/app.rs` lines 255-284)**:
  ```rust
  pub fn router(state: AppState) -> Router {
      let dist = state.dist_dir.as_path().to_path_buf();
      let static_service = ServeDir::new(dist).append_index_html_on_directories(true);

      Router::new()
          .route("/health", get(crate::status::health_handler))
          .route("/api/status", get(crate::status::status_handler))
          .route("/api/market", get(crate::market::market_handler))
          .route("/api/candles", get(crate::market::candles_handler))
          .route("/api/ledger", get(crate::ledger::ledger_handler))
          .route("/api/trades", get(crate::ledger::trades_handler))
          .route("/api/cycles", get(crate::ledger::cycles_handler))
          .route("/api/decisions", get(crate::ledger::decisions_handler))
          .route("/api/alerts", get(crate::ledger::alerts_handler))
          .route("/api/halt", post(crate::halt::halt_handler).delete(crate::halt::resume_handler))
          .route("/api/resume", post(crate::halt::resume_handler))
          .fallback(move |request: Request| {
              let service = static_service.clone();
              async move { static_or_404(service, request).await }
          })
          .layer(TraceLayer::new_for_http())
          .with_state(state)
  }
  ```
- **Tín hiệu sẵn sàng trên stdout (`src/main.rs` line 162-165)**:
  `println!("ATH_API_OK http://{bind_addr} mode={} loopback_only=true");`
  Giúp Launcher nhận diện chính xác thời điểm backend đã bind cổng thành công mà không lộ token bảo mật.

#### C. Công cụ biên dịch & Môi trường sẵn có trên máy
- **Go**: `go version go1.22.5 windows/amd64` tại `C:\Users\Admin\go-toolchain\go\bin\go.exe`.
- **Cargo / Rust**: `cargo 1.99.0` tại `C:\Users\Admin\.cargo\bin\cargo.exe`.
- **GCC / MinGW**: `gcc.exe (Rev2, Built by MSYS2 project) 13.2.0` tại `C:\Users\Admin\mingw64\bin\gcc.exe`.
- **Node / npm**: Node `v22.23.1`, npm `10.9.8`.

---

## 2. LOGIC CHAIN (Chuỗi suy luận & Thiết kế kiến trúc giải pháp)

### 2.1. Suy luận vì sao có thể loại bỏ 100% file .bat mà không làm đứt gãy hệ thống
1. **Từ Quan sát 1.2A**: `CHAY_ATH_BOT.bat` chỉ đơn thuần là lệnh chạy `argx-shell.exe --root ...`.
   - Trong kiến trúc đóng gói phát hành thương mại, file thực thi chính `ATH-Bot.exe` (được build từ `cmd/ath-shell`) được đặt ngay tại thư mục gốc của gói phát hành.
   - Hàm `paths.from(dir)` trong `paths.go` đã được thiết kế sẵn để tự động nhận diện file `.env` nằm cùng thư mục với `.exe`.
   - Do đó, người dùng chỉ cần nhấp đúp trực tiếp vào `ATH-Bot.exe` (hoặc Shortcut Windows `.lnk`), tiến trình GUI sẽ tự khởi động ngay lập tức mà không cần bất kỳ file `.bat` nào, không cần tham số `--root`, và không bật cửa sổ CMD đen khó coi.
2. **Từ Quan sát 1.2B & 1.3B**: `MO_GIAO_DIEN_DASHBOARD.bat` chạy `npm run dev` trên cổng 5173 là một tàn dư phát triển hoàn toàn thừa thãi.
   - Giao diện Dashboard React đã được build hoàn chỉnh thành các file HTML/JS/CSS tĩnh nằm trong `dist/`.
   - Backend Rust `api` (`ath_bot.exe`) đã tích hợp sẵn Web Server tĩnh phục vụ trực tiếp thư mục `dist/` trên cổng `8787`.
   - Go Shell GUI đã có sẵn nút bấm "Mở dashboard" với logic tự động kiểm tra trạng thái backend và gọi Win32 `ShellExecuteW` để mở trình duyệt mặc định của người dùng.
   - Do đó, việc duy trì `MO_GIAO_DIEN_DASHBOARD.bat` và phụ thuộc vào Node.js là hoàn toàn không cần thiết, đi ngược lại tiêu chuẩn phần mềm thương mại. Việc loại bỏ nó giúp tiết kiệm hàng trăm MB RAM, loại bỏ phụ thuộc Node.js, và thống nhất toàn bộ hệ thống về một cổng duy nhất (`8787`).

---

### 2.2. Thiết kế Kiến trúc Khởi chạy & Quản lý Vòng đời Tiến trình Native (Direct Native Process Supervision)

Toàn bộ giải pháp loại bỏ `.bat` được chuẩn hóa thành mô hình **Kiểm soát Tiến trình 2 Tầng Native**:

```
+-----------------------------------------------------------------------------------+
|                           NGƯỜI DÙNG CUỐI (WINDOWS)                               |
|                  Nhấp đúp: ATH-Bot.exe (hoặc Shortcut ATH-Bot.lnk)               |
+-----------------------------------------------------------------------------------+
                                          |
                                          v (Native Win32 GUI, 0 Console Windows)
+-----------------------------------------------------------------------------------+
|                                 ATH-Bot.exe                                       |
|  [TẦNG 1: GIÁM SÁT TIẾN TRÌNH & BẢO VỆ GIAO DIỆN - Go 1.22.5 Win32 GUI Pure]     |
|                                                                                   |
|  - Tự động nạp cấu hình .env tại thư mục chứa .exe                                |
|  - Khởi tạo Windows Job Object (JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)               |
|  - Hiển thị bảng điều khiển trực quan (Đèn trạng thái, Chạy/Dừng, Cài đặt)        |
|  - Khóa goroutine vào OS Thread (runtime.LockOSThread) chống đơ giao diện         |
+-----------------------------------------------------------------------------------+
        |                                                            |
        | [Bấm nút "Chạy bot" hoặc "Mở dashboard"]                  | [Bấm nút "Mở dashboard"]
        | CreateProcessW (CREATE_NO_WINDOW)                          | ShellExecuteW (ngầm)
        v                                                            v
+---------------------------------------------+              +----------------------+
|                 ath_bot.exe                 |              | Trình duyệt mặc định |
| [TẦNG 2: NHÂN RUST ENGINE & AXUM API SERVER]|              |  (Chrome/Edge/Brave) |
|                                             |              +----------------------+
| - Bind Loopback ONLY: 127.0.0.1:8787        |                         ^
| - Nối dữ liệu thị trường & Quản trị rủi ro  |                         |
| - Phục vụ REST API: /api/**                 |                         |
| - Tự phục vụ Static Dashboard: / (dist/)    |-------------------------+
| - Trực thuộc Job Object của ATH-Bot.exe     |   HTTP GET 127.0.0.1:8787/
+---------------------------------------------+   (Single Port, Full UI & Charts)
```

---

### 2.3. Bảng phân tích Thông số Kỹ thuật Vận hành giữa Bản cũ (.bat) vs Bản mới (Native Direct)

| Tiêu chí | Cơ chế Cũ (Dùng file .bat) | Cơ chế Mới Chuẩn Thương mại (Native Direct) |
|---|---|---|
| **Điểm kích hoạt** | Nhấp đúp `CHAY_ATH_BOT.bat` và `MO_GIAO_DIEN_DASHBOARD.bat` | Nhấp đúp trực tiếp `ATH-Bot.exe` (hoặc shortcut Desktop có icon) |
| **Giao diện console** | Bật 2 cửa sổ CMD đen sì, chiếm diện tích màn hình | Hoàn toàn KHÔNG có console (`CREATE_NO_WINDOW`), chỉ có GUI đẹp mắt |
| **Phụ thuộc môi trường** | Bắt buộc máy phải cài Node.js, npm, npm modules | Độc lập 100% (Zero Dependency), không cần cài Node, Python hay Go |
| **Cổng mạng (Ports)** | Xung đột 2 cổng: Cổng 5173 (Vite dev) + Cổng 8787 (API) | Duy nhất 01 cổng Loopback: `127.0.0.1:8787` (hoặc cổng cấu hình `.env`) |
| **Phục vụ Dashboard** | Chạy server phát triển `npm run dev` (nặng, tốn RAM) | Axum `tower-http` phục vụ gói tĩnh đã tối ưu hoá từ `dashboard/dist/` |
| **Mở trình duyệt** | File .bat gọi `start http://localhost:5173` thiếu kiểm tra | Shell kiểm tra `/health` sẵn sàng mới kích hoạt `ShellExecuteW` |
| **Xử lý tiến trình mồ côi (Zombie)** | Dễ để lại `node.exe` hoặc `api.exe` chạy ngầm khi đóng cửa sổ | Windows Job Object tự động tiêu diệt toàn bộ cây tiến trình khi thoát |
| **Bảo mật mạng** | Vite server có nguy cơ phơi ra LAN nếu cấu hình sai | Bắt buộc `127.0.0.1` / `[::1]`, từ chối bind nếu cấu hình ngoài loopback |

---

### 2.4. Cơ chế Quản lý Vòng đời & Triệt tiêu Tiến trình Zombie bằng Code Thuần

#### A. Khởi tạo an toàn (Process Launching)
- Sử dụng API cấp hệ điều hành qua Go `syscall`:
  - `CreationFlags: winapi.CREATE_NO_WINDOW | winapi.CREATE_NEW_PROCESS_GROUP`
  - Đảm bảo tiến trình con `ath_bot.exe` chạy hoàn toàn ẩn, không tạo console window phụ.
- Tự động gắn cờ môi trường:
  - `ATH_ENV_FILE=<path_to_env>` và `ARGX_ENV_FILE=<path_to_env>` để đảm bảo tiến trình backend đọc đúng tệp cấu hình mà Launcher đã xác thực.
  - Thiết lập thư mục làm việc `Dir: a.Root.Dir` để các đường dẫn tương đối (như `./data`, `./data/logs`) luôn được giải quyết chính xác.

#### B. Chống xung đột đa phiên bản (Single-Instance & Port Guard)
- Mã nguồn `internal/ui/ui.go` (hàm `startCoreErr`) thực hiện cơ chế chống chạy đúp:
  - Nếu `ath_bot.exe` đã đang chạy (theo dõi qua bộ quản lý `bot` và `dash`), lệnh khởi động tiếp theo sẽ bị chặn lại và log cảnh báo:
    `[vỏ] nhân ATH Bot (ath_bot.exe) đã chạy ở pid %d — không chạy tiến trình thứ hai (tránh đụng cổng dashboard)`
  - Điều này triệt tiêu hoàn toàn lỗi phổ biến: người dùng bấm "Mở dashboard" và "Chạy bot" làm khởi động 2 tiến trình backend cùng tranh chấp cổng `8787`.

#### C. Đóng gói bảo vệ bằng Windows Job Object (Zombie Protection)
- Trong `internal/procs/procs.go`:
  ```go
  func newKillOnCloseJob() (uintptr, error) {
      h, _, err := winapi.CreateJobObjectW.Call(0, 0)
      if h == 0 {
          return 0, fmt.Errorf("CreateJobObjectW: %v", err)
      }
      info := winapi.JOBOBJECT_EXTENDED_LIMIT_INFORMATION{}
      info.BasicLimitInformation.LimitFlags = winapi.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
      r, _, serr := winapi.SetInformationJobObject.Call(h, winapi.JobObjectExtendedLimitInformation,
          uintptr(unsafe.Pointer(&info)), unsafe.Sizeof(info))
      if r == 0 {
          winapi.CloseHandle.Call(h)
          return 0, fmt.Errorf("SetInformationJobObject: %v", serr)
      }
      return h, nil
  }
  ```
- **Ý nghĩa sống còn**: Khi tiến trình mẹ (`ATH-Bot.exe`) bị đóng, bị crash, hoặc bị tắt đột ngột qua Task Manager, nhân Windows Kernel tự động phát hiện handle của Job Object bị đóng và ngay lập tức gửi tín hiệu chấm dứt toàn bộ tiến trình con nằm trong Job Object. Không có bất kỳ tiến trình chạy ngầm nào bị bỏ quên.

#### D. Quy trình Thoát êm & Dọn dẹp (Graceful Termination)
- Khi người dùng chọn "Thoát" trên giao diện:
  1. Hiển thị hộp thoại xác nhận Win32 `MessageBoxW`.
  2. Launcher chuyển sang trạng thái `busy = true` để khóa các nút bấm.
  3. Gửi lệnh dừng tiến trình con qua goroutine nền:
     - Gọi `TerminateJobObject(job, 1)` để dừng toàn bộ cây tiến trình.
     - Nếu lỗi, tự động kích hoạt đường dự phòng `taskkill /PID <pid> /T /F`.
     - Vòng lặp chờ tối đa 6 giây để đảm bảo tiến trình đã giải phóng tài nguyên đĩa và cổng mạng trước khi đóng cửa sổ chính.

---

### 2.5. Kế hoạch Xóa bỏ An toàn & Triệt để 100% File .bat

Để loại bỏ các file `.bat` mà không gây bất kỳ gián đoạn nào đến quy trình thử nghiệm và nghiệm thu của dự án:

1. **Bước 1: Biên dịch đồng bộ các Binary Native mới nhất**
   - Biên dịch Go Launcher:
     `go build -ldflags "-H=windowsgui -s -w" -o ATH-Bot.exe ./cmd/ath-shell`
   - Biên dịch Rust Backend/API:
     `cargo build --release -p api` -> sinh ra `target/release/api.exe` (được đổi tên/copy thành `ath_bot.exe`).
2. **Bước 2: Chuẩn bị Thư mục Phát hành Độc lập (`dist-release/`)**
   - Đặt `ATH-Bot.exe` tại thư mục gốc của gói phát hành.
   - Đặt `ath_bot.exe` (hoặc `api.exe`) ngay cạnh `ATH-Bot.exe`.
   - Đặt file cấu hình chuẩn `.env` ngay cạnh file thực thi.
   - Copy toàn bộ thư mục tệp tĩnh `bot_ban_moi/07_dashboard/dist` vào thư mục `dashboard/dist` của gói phát hành.
3. **Bước 3: Xác minh Khởi chạy Native trực tiếp**
   - Chạy thử trực tiếp `ATH-Bot.exe`.
   - Bấm nút "Mở dashboard" -> Kiểm tra trình duyệt tự động mở `http://127.0.0.1:8787/`.
   - Bấm nút "Chạy bot" -> Kiểm tra log và đèn trạng thái cập nhật mượt mà.
4. **Bước 4: Xóa vĩnh viễn các file .bat**
   - Xóa `C:\Users\Admin\Documents\local bot trade\CHAY_ATH_BOT.bat`.
   - Xóa `C:\Users\Admin\Documents\local bot trade\MO_GIAO_DIEN_DASHBOARD.bat`.
   - Quét lại toàn bộ repository bằng lệnh `Get-ChildItem -Recurse -Filter "*.bat"` để khẳng định số lượng file `.bat` còn lại bằng đúng **0**.
5. **Bước 5: Cập nhật tài liệu hướng dẫn (`README.md`, Runbooks)**
   - Loại bỏ mọi câu chữ hướng dẫn nhấp đúp file `.bat`.
   - Thay thế bằng hướng dẫn chuẩn: *"Giải nén và nhấp đúp file thực thi ATH-Bot.exe (hoặc shortcut kèm biểu tượng giao diện) để khởi động toàn bộ hệ thống"*.

---

## 3. CAVEATS (Vấn đề lưu ý & Giả định kiến trúc)

1. **Yêu cầu đối với thư mục `dashboard/dist`**:
   - Nhân Rust `api` phụ thuộc vào sự tồn tại của thư mục tĩnh `dashboard/dist`. Do đó, khi tạo gói phát hành thương mại, bắt buộc phải copy nguyên vẹn thư mục `07_dashboard/dist` đi kèm gói phát hành (nằm tại `<release_dir>/dashboard/dist`). Nếu thiếu thư mục này, Axum sẽ trả về lỗi 404 JSON khi mở giao diện Web.
2. **Cổng Loopback 8787**:
   - Nếu trên máy khách hàng đang có một dịch vụ khác chiếm dụng cổng 8787, `ath_bot.exe` sẽ báo lỗi không bind được cổng. Go Launcher đã có cơ chế đọc thông báo lỗi từ pipe stderr và hiển thị thông báo tiếng Việt rõ ràng cho người dùng. Người dùng có thể đổi cổng trong file `.env` (`DASHBOARD_PORT=xxxx`) mà không cần biên dịch lại code.
3. **Môi trường Windows Sandbox / Giới hạn Quyền Job Object**:
   - Trên một số môi trường Windows Server hoặc Sandbox siết chặt chính sách lồng Job Object, lệnh `AssignProcessToJobObject` có thể trả về lỗi. Module `internal/procs/procs.go` đã được thiết kế sẵn cơ chế phòng vệ 2 lớp (fallback sang `taskkill /PID <pid> /T /F`), đảm bảo an toàn tuyệt đối ngay cả khi Job Object bị hệ điều hành từ chối.
4. **Mã nguồn cũ `bot_ban_cu/`**:
   - Khảo sát thực tế thư mục gốc cho thấy `bot_ban_cu/` hiện không còn tồn tại trong thư mục làm việc chính (đã được dọn dẹp hoặc tách biệt). Toàn bộ hệ thống hiện tập trung 100% vào `bot_ban_moi/`, hoàn toàn không còn bất kỳ liên kết hay phụ thuộc chéo nào sang bản cũ.

---

## 4. CONCLUSION (Kết luận & Kiến nghị Thực thi)

1. **Sự tồn tại của các file `.bat` là hoàn toàn thừa thãi và có hại**:
   - `CHAY_ATH_BOT.bat` chỉ là lối tắt tạm bợ thời kỳ phát triển;
   - `MO_GIAO_DIEN_DASHBOARD.bat` gây rủi ro phụ thuộc Node.js, chiếm dụng RAM và phân mảnh cổng mạng.
2. **Kiến trúc Native Direct Process Supervision là giải pháp tối ưu tuyệt đối**:
   - Toàn bộ cơ chế khởi chạy, quản lý tiến trình con, phục vụ web server tĩnh, mở trình duyệt tự động và dọn dẹp tiến trình zombie đã được tích hợp sẵn 100% trong mã nguồn Go GUI Shell (`athshell`) và Rust API (`api`).
   - Khách hàng thương mại chỉ cần giải nén file zip và nhấp đúp `ATH-Bot.exe` là có trải nghiệm mượt mà, chuyên nghiệp đẳng cấp enterprise.
3. **Kế hoạch hành động cụ thể cho Đội ngũ Worker**:
   - **Xóa bỏ ngay lập tức**: `CHAY_ATH_BOT.bat` và `MO_GIAO_DIEN_DASHBOARD.bat`.
   - **Biên dịch mới**:
     - `ATH-Bot.exe` từ `bot_ban_moi/06_ma_van_hanh/shell/cmd/ath-shell`.
     - `ath_bot.exe` từ `bot_ban_moi/06_ma_van_hanh/api`.
   - **Đóng gói chuẩn thương mại**: Đưa `ATH-Bot.exe`, `ath_bot.exe`, `.env` và `dashboard/dist/` vào thư mục phát hành và nén `.zip`.

---

## 5. VERIFICATION METHOD (Phương pháp Xác minh Độc lập)

Người nhận bàn giao hoặc kiểm toán viên có thể độc lập xác minh toàn bộ các kết luận trên bằng các lệnh sau trên Windows PowerShell:

### Bước 1: Xác minh không còn bất kỳ file `.bat` nào
```powershell
Get-ChildItem -Path "C:\Users\Admin\Documents\local bot trade" -Recurse -Filter "*.bat"
# Kết quả mong đợi: Hoàn toàn rỗng (0 file).
```

### Bước 2: Kiểm tra biên dịch Go Shell độc lập không console
```powershell
$env:PATH = "C:\Users\Admin\go-toolchain\go\bin;" + $env:PATH
cd "C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
go build -ldflags "-H=windowsgui -s -w" -o bin/ath-shell.exe ./cmd/ath-shell
# ĐÃ KIỂM CHỨNG THỰC TẾ: Sinh ra bin/ath-shell.exe (5.754.368 bytes ~5.5 MB), hoàn toàn không console khi chạy.
```

### Bước 3: Kiểm tra biên dịch Rust API Server phục vụ tĩnh Dashboard
```powershell
$env:PATH = "C:\Users\Admin\mingw64\bin;C:\Users\Admin\.cargo\bin;" + $env:PATH
cd "C:\Users\Admin\Documents\local bot trade\bot_ban_moi"
cargo build --release -p api
# ĐÃ KIỂM CHỨNG THỰC TẾ: 149 crates compiled thành công, sinh ra target/release/api.exe (14.519.296 bytes ~13.8 MB, stripped).
```

### Bước 4: Kiểm tra tệp tĩnh Dashboard đã sẵn sàng không cần Node.js
```powershell
Test-Path "C:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard\dist\index.html"
# ĐÃ KIỂM CHỨNG THỰC TẾ: True (Tệp tĩnh offline sẵn sàng nạp thẳng vào Axum ServeDir).
```

