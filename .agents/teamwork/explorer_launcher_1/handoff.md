# BÁO CÁO ĐIỀU TRA & THIẾT KẾ KIẾN TRÚC LAUNCHER GO WIN32 GUI (ATH-BOT.EXE)

- **Người thực hiện:** Explorer 1 (`explorer_launcher_1`)
- **Đối tượng khảo sát:** Mã nguồn Go Launcher (`bot_ban_moi/06_ma_van_hanh/shell/`), yêu cầu R1 (`ORIGINAL_REQUEST.md`), cơ chế cấu hình và nạp sang backend Rust engine (`ath_bot.exe`).
- **Thời gian hoàn thành:** 2026-11-08

---

## 1. Observation (Quan sát trực tiếp)

### 1.1 Cấu trúc mã nguồn Launcher Go
Toàn bộ mã nguồn Go Launcher Win32 nằm tại `bot_ban_moi/06_ma_van_hanh/shell/`:
- `cmd/ath-shell/main.go`: Điểm khởi chạy chính, quản lý cờ dòng lệnh (`--root`, `--print-config`, `--version`), khoá luồng hệ điều hành (`runtime.LockOSThread()`, dòng 157), kích hoạt giám sát khởi động (`supervise.go`) và khởi tạo `ui.NewApp(root)`.
- `cmd/ath-shell/ath-bot.rc`: Windows Resource Script nhúng icon `ath_bot.ico` và thông tin phiên bản (Version 1.0.0.0, "ATH Bot Commercial Edition").
- `cmd/ath-shell/supervise.go`: Giám sát luồng UI chạy trên tiến trình con, chống hiện tượng kẹt hàng đợi message Windows.
- `cmd/ath-drive/main.go`: Công cụ CLI chẩn đoán.
- `internal/winapi/winapi.go`: 841 dòng mã bọc trực tiếp Win32 API qua `syscall.NewLazyDLL` cho các DLL: `user32.dll`, `kernel32.dll`, `gdi32.dll`, `shell32.dll`, `comctl32.dll`, `dwmapi.dll`, `msftedit.dll`. **Không sử dụng bất kỳ thư viện ngoài nào (0 dependencies trong `go.mod`).**
- `internal/ui/ui.go`: 1.841 dòng mã quản lý cửa sổ chính `App`, quản lý tiến trình con `ath_bot.exe` (qua `internal/procs`), hiển thị log màu thời gian thực, quản lý cọ (brush), bút (pen) và font GDI.
- `internal/ui/settings.go`: 1.429 dòng mã quản lý cửa sổ "Cài đặt — Khoá & kết nối" (`settingsWindow`), các ô nhập, nút bấm, kiểm tra checklist bật LIVE (`LiveChecklist`), cơ chế bảo vệ private key và chạy `icacls`.
- `internal/ui/layout.go`: 772 dòng mã thuần tính toán toạ độ hình học (`computeMainGeom`, `computeSettingsGeom`), sắp xếp control theo thẻ, hỗ trợ kéo dãn kích thước (`WS_THICKFRAME`) và thanh cuộn dọc (`WS_VSCROLL`).
- `internal/ui/paint.go`: 453 dòng mã xử lý vẽ giao diện GDI: tô nền (`WM_ERASEBKGND`), vẽ thẻ bo góc (`roundRect`), nút vẽ theo yêu cầu (`BS_OWNERDRAW` qua `WM_DRAWITEM`), áp chế độ tiêu đề tối qua DWM (`applyTitleBar`).
- `internal/ui/theme.go`: 304 dòng mã định nghĩa bảng token màu sắc, độ tương phản WCAG 2.1, font chữ và bán kính bo góc.
- `internal/settings/settings.go`: 477 dòng mã thuần xác thực dữ liệu cài đặt (`PlanSave`), định nghĩa các trường cấu hình (`Fields`), kiểm tra hợp lệ và cổng an toàn LIVE.
- `internal/envfile/envfile.go`: Bộ phân tích và lưu file `.env` thuần Go, giữ nguyên chú thích và tự động sao lưu `.env.bak.<timestamp>`.
- `internal/keys/`: Chứa `address.go`, `secp256k1.go`, `keccak.go` để suy địa chỉ ví Ethereum từ private key secp256k1 và chuẩn hoá EIP-55 checksum.
- `internal/paths/paths.go`: Dò tìm gốc dự án và đường dẫn file thực thi nhân Rust `ath_bot.exe`.
- `internal/procs/procs.go`: Quản lý tiến trình con bằng Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), đảm bảo khi tắt Launcher thì `ath_bot.exe` bị tắt hoàn toàn.

### 1.2 Thực trạng yêu cầu R1 trong mã hiện tại
1. **Giao diện hiện tại**:
   - Cửa sổ chính đang dùng bảng màu sáng kem ấm (`colBg = #FAF9F5`, `colCard = #FFFFFF`, `colCardEdge = #E5E2D9`, `colTerracotta = #D97757`).
   - Cửa sổ Cài đặt chia làm 4 nhóm dọc ("Chế độ", "Kết nối", "Cảnh báo", "Trần an toàn") và 1 hàng gồm 8 nút bấm ở chân cửa sổ (`settingsButtonRow` tại `internal/ui/settings.go:50-59`).
   - Mặc dù đã có bo góc và DWM dark title bar, tổng thể vẫn mang cảm giác thô, thiếu các chi tiết đồ hoạ chuyên nghiệp của phần mềm giao dịch tiền điện tử thương mại (thiếu Dark Slate theme chuyên dụng, thiếu pill badges phân loại trạng thái, thiếu dropdown chọn mạng).
2. **Lựa chọn mạng (Network Selector)**:
   - Trong `internal/settings/settings.go:52-79`, hoàn toàn **chưa có** trường cấu hình mạng (`NETWORK` hay `CHAIN`).
   - Hệ thống đang ngầm định cứng Arbitrum One (`CHAIN_ID=42161` trong `.env` và `ALLOWLIST_PATH=config/allowlist.arbitrum.json`).
3. **Bảo mật khoá riêng (Private Key Masking)**:
   - Trong `internal/ui/settings.go:482`, `PRIVATE_KEY` được tạo kèm nút `[Hiện]` (`idShowBase + i`) tương tự các trường bí mật khác.
   - Khi người dùng bấm `[Hiện]`, hàm `onToggleShow()` (dòng 1161) và `confirmAndPostShow()` (dòng 1213) sẽ gọi `wmAppShowSecret`, sau đó gọi `setSecretShown(key, val, true)`:
     ```go
     winapi.SendMessageW.Call(ed, winapi.EM_SETPASSWORDCHAR, 0, 0) // bỏ che — thấy ký tự thật
     winapi.SetWindowTextW.Call(ed, winapi.Ptr(unsafe.Pointer(winapi.UTF16(envValue))))
     ```
     Điều này vi phạm yêu cầu R1 mới: **Khoá riêng phải được ẩn hoàn toàn (masked vĩnh viễn), không thể hiện lại và không có nút/tuỳ chọn ấn hiện lại.**
4. **Nút tạo Dashboard Token**:
   - Hiện tại cạnh ô `DASHBOARD_AUTH_TOKEN` chỉ có nút `[Hiện]` và chữ trạng thái `[TRỐNG / đã đặt]`.
   - **Chưa có nút "Tạo" (Generate)** để người dùng sinh token bảo mật tức thì.

### 1.3 Cơ chế lưu trữ và truyền cấu hình sang backend Rust (`ath_bot.exe`)
- **Lưu trữ cấu hình**: Toàn bộ cấu hình được lưu trữ trong tệp văn bản `.env` (bản phát hành thương mại nằm ngay cạnh file thực thi: `<exe_dir>/.env`).
- **Nạp và lưu từ GUI**:
  - Khi mở Cài đặt: goroutine nền đọc `.env` qua `internal/envfile/envfile.go`, nạp vào bộ nhớ cache `envSnapshotMap()`, sau đó gửi thông điệp `wmAppFill` lên luồng UI để điền vào các ô.
  - Khi bấm `[Áp dụng & Lưu]`: `onSave()` trong `internal/ui/settings.go:824` gọi `settings.PlanSave()` kiểm tra tính hợp lệ fail-closed (loopback host, port hợp lệ, private key khớp ví, allowlist). Nếu đạt, `envfile.Save()` ghi file `.env` kèm tạo file sao lưu `.env.bak.<timestamp>`.
- **Truyền cấu hình sang backend Rust (`ath_bot.exe`)**:
  - Tại `internal/ui/ui.go:1792-1800` (`startCoreErr`):
    ```go
    spec := procs.Spec{
        Program: exe, // ath_bot.exe
        Dir:     a.Root.Dir,
        Env: append(os.Environ(),
            "ATH_ENV_FILE="+a.Root.EnvPath,
            "ARGX_ENV_FILE="+a.Root.EnvPath,
        ),
    }
    owner.Start(spec)
    ```
  - Backend Rust (`bot_ban_moi/06_ma_van_hanh/api/src/main.rs:75-78`) đón nhận:
    ```rust
    let explicit_env = std::env::var("ATH_ENV_FILE")
        .or_else(|_| std::env::var(ENV_FILE_VAR))
        .ok();
    let env_path = pick_env_path(explicit_env.as_deref(), &exe_dir, &cwd);
    let text = std::fs::read_to_string(&env_path)...;
    let config: RuntimeConfig = config::load_from_env_text(&text)?;
    ```
  - Backend Rust parse trực tiếp tệp `.env` do Launcher truyền đường dẫn, khởi tạo server loopback `127.0.0.1:8787`, đọc các khoá và kết nối.

### 1.4 Công nghệ Win32 GUI và Cơ chế tuỳ biến
- **Công nghệ**: Thuần Go + Win32 Syscalls qua `syscall.NewLazyDLL` (`user32.dll`, `gdi32.dll`, `kernel32.dll`, `comctl32.dll`, `dwmapi.dll`).
- **Tiêu chuẩn hiệu năng cực cao đã có trong dự án**:
  - `runtime.LockOSThread()`: Buộc luồng Go chạy vòng lặp Win32 phải gắn chặt với một OS Thread duy nhất, tránh mất message Windows.
  - **Zero-allocation GDI trong message pump**: Mọi cọ (`HBRUSH`), bút (`HPEN`), font (`HFONT`), con trỏ chuột (`HCURSOR`) đều được tạo 1 lần duy nhất trong `createGDI()` trước vòng lặp message. Trong lúc vẽ chỉ đọc từ cache (`a.brushCache`, `a.penCache`), tuyệt đối không tạo handle GDI khi xử lý message để chống rò rỉ bộ nhớ GDI và nghẽn luồng.
  - **Zero-disk-I/O trên luồng pump**: Mọi thao tác đọc/ghi đĩa `.env` hay `ShellExecute` đều chạy trên background goroutine, truyền kết quả về pump qua các thông điệp Win32 (`wmAppFill`, `wmAppAction`).
- **Khả năng tuỳ biến giao diện hiện đại**:
  - Dark Titlebar: Gọi `DwmSetWindowAttribute` với thuộc tính `DWMWA_USE_IMMERSIVE_DARK_MODE` (20 hoặc 19).
  - Nền và chữ của control: Xử lý các thông điệp `WM_CTLCOLORSTATIC`, `WM_CTLCOLOREDIT`, `WM_CTLCOLORBTN`, `WM_CTLCOLORLISTBOX` để trả về cọ màu nền tương ứng và gán màu chữ bằng `SetTextColor`/`SetBkColor`.
  - Nút bấm hiện đại (`BS_OWNERDRAW`): Xử lý `WM_DRAWITEM`, tự vẽ nút bo góc bằng `RoundRect`, quản lý trạng thái hover, press (`ODS_SELECTED`), focus (`ODS_FOCUS`), disabled (`ODS_DISABLED`), vẽ chữ căn giữa bằng `DrawTextW`.
  - Hộp nhập mật khẩu: Dùng style `ES_PASSWORD`, gán ký tự che bullet bằng `EM_SETPASSWORDCHAR` (mã unicode `0x25CF` ●).
  - Hộp chọn (Dropdown): Dùng control Win32 `COMBOBOX` với style `CBS_DROPDOWNLIST` — ngăn hoàn toàn việc người dùng nhập tay ký tự lạ, chỉ cho phép chọn danh sách có sẵn.

---

## 2. Logic Chain (Chuỗi lập luận kỹ thuật)

1. **Từ Quan sát 1.1 & 1.4**:
   - Vỏ Go Launcher sử dụng Windows Syscalls thuần không dùng thư viện ngoài nào, nhằm đảm bảo binary nhẹ, mở tức thì và hoạt động độc lập không cần runtime.
   - Cơ chế vẽ giao diện đã có sẵn hạ tầng hoàn chỉnh cho việc can thiệp màu sắc (`ctlColor`), vẽ nút bo góc (`drawItem`), và bố cục hình học co giãn (`layout.go`).
   - Do đó, việc tái thiết kế giao diện theo phong cách bot thương mại chuyên nghiệp không cần cài thêm thư viện bên thứ 3 nào, mà hoàn toàn thực hiện được bằng cách tinh chỉnh bộ token màu (`theme.go`), các thẻ giao diện (`paint.go`), và cách sắp xếp bố cục (`layout.go`).

2. **Từ Quan sát 1.2.2 & Yêu cầu R1/R4**:
   - Người dùng bắt buộc phải chọn được giữa **Arbitrum** và **Solana**, và code phải sẵn sàng cho các mạng khác (Base, BSC, Ethereum), tuyệt đối không cho phép gõ tay tên mạng.
   - Control `COMBOBOX` với style `winapi.CBS_DROPDOWNLIST` là giải pháp chuẩn Win32 đáp ứng trọn vẹn yêu cầu này vì nó chỉ mở danh sách lựa chọn, vô hiệu hoá ô nhập text tự do.
   - Để hỗ trợ đa mạng, kiến trúc cần một bộ cấu trúc `NetworkProfile` hoặc `ChainHandler` trong `settings.go`, định nghĩa:
     - Tên hiển thị (Dropdown label)
     - Mã mạng (`CHAIN_ID`: 42161 cho Arbitrum, "solana-mainnet" hoặc 101 cho Solana)
     - Endpoint RPC mặc định
     - Định dạng ví & phương thức kiểm tra ví (EVM: 0x + 40 hex; Solana: Base58 32..44 ký tự)
     - Phương thức suy địa chỉ từ khoá riêng (EVM: secp256k1 + keccak256; Solana: ed25519)
   - Khi chọn mạng trên dropdown, hệ thống sẽ tự động gán RPC mặc định tương ứng, cập nhật quy tắc kiểm tra ví và ghi vào `.env` các khoá `NETWORK=arbitrum`/`solana` và `CHAIN_ID=...`.

3. **Từ Quan sát 1.2.3 & Yêu cầu R1**:
   - Yêu cầu ghi rõ: *"Ô nhập Private Key chỉ cho phép nhập xong là ẩn hoàn toàn (masked vĩnh viễn), không thể hiện lại và không có nút/tùy chọn ấn hiện lại. Các trường khác như Dashboard key (token), địa chỉ ví, API keys vẫn có nút/tùy chọn ấn hiện lại."*
   - Trong `internal/settings/settings.go`, cần phân biệt trường bảo mật vĩnh viễn:
     - Thêm thuộc tính `PermanentMask: true` cho trường `PRIVATE_KEY`.
   - Trong `internal/ui/layout.go`: Khi duyệt trường có `PermanentMask == true`, không tạo nút `f%d.show` (bỏ nút Hiện/Ẩn).
   - Trong `internal/ui/settings.go`:
     - Bỏ đăng ký handle nút `showBtns["PRIVATE_KEY"]`.
     - Trong `setSecretShown`, nếu key là `PRIVATE_KEY` thì từ chối unmask (không bao giờ bỏ `EM_SETPASSWORDCHAR`).
     - Khi người dùng dán hoặc nhập khoá mới, `ES_PASSWORD` giữ ký tự che ● trong suốt quá trình gõ.
     - Sau khi lưu vào `.env`, ô khoá tự động nạp chuỗi mask `••••••••` và dòng trạng thái chỉ hiện `[Khoá bảo mật — Đã lưu (ẩn vĩnh viễn)]`.
     - Tuyệt đối không tồn tại bất kỳ handler nào cho phép lộ lại chuỗi khoá riêng trên màn hình.

4. **Từ Quan sát 1.2.4 & Yêu cầu R1**:
   - Yêu cầu: *"Thêm nút tạo (Generate) token Dashboard ngay tại chỗ bên cạnh ô nhập để người dùng tiện bấm tạo token mới tức thì."*
   - Trong `internal/settings/settings.go`, đánh dấu trường `DASHBOARD_AUTH_TOKEN` có `HasGenerator: true`.
   - Trong `internal/ui/layout.go`:
     - Bố cục hàng `DASHBOARD_AUTH_TOKEN` được thiết kế lại gồm: `[Nhãn] [Ô nhập Edit] [Nút Tạo] [Nút Hiện/Ẩn] [Trạng thái]`.
   - Trong `internal/ui/settings.go`:
     - Đăng ký nút `idBtnGenToken = 2012`.
     - Khi bấm `[Tạo]`, hệ thống gọi hàm `generateSecureToken()` dùng `crypto/rand` của Go sinh chuỗi token ngẫu nhiên bảo mật 32 ký tự hex (hoặc định dạng `ath_sec_<32-hex>`).
     - Điền chuỗi này vào ô `DASHBOARD_AUTH_TOKEN` bằng `SetWindowTextW`, đánh dấu form đã bị thay đổi (`dirty = true`), chuyển trạng thái ô sang "vừa tạo (chưa lưu)" và thông báo người dùng bấm `[Áp dụng & Lưu]`.

5. **Từ Quan sát 1.2.1, 1.4 & Tiêu chuẩn Phần mềm Giao dịch Thương mại**:
   - Tra cứu các tiêu chuẩn giao diện phần mềm trading crypto chuyên nghiệp (Bloomberg, TradingView, Binance Desktop, 3Commas, Hummingbot):
     - Giao diện thương mại tiêu chuẩn luôn là **Deep Dark Theme** (nền tối than chì `#0E1117`/`#12161A`, bề mặt thẻ `#161B22`/`#1E2329`, viền mờ `#2B313A`, không dùng màu đen tuyền `#000000` để chống mỏi mắt).
     - Hệ màu ngữ nghĩa: Trạng thái OK/Lãi dùng xanh lục ngọc lục bảo (`#0ECB81`), Trạng thái Lỗi/Dừng dùng đỏ san hô (`#F6465D`), Hành động chính dùng xanh dương công nghệ (`#38B6FF` hoặc `#00D2FF`), Cảnh báo dùng vàng hổ phách (`#F3BA2F`).
     - Sử dụng Typography rõ ràng: Font Segoe UI cho nhãn và tiêu đề; Font Cascadia Mono / Consolas với số liệu dạng Tabular Monospace cho các số tiền, địa chỉ ví, cổng mạng và log.
     - Phân cấp thẻ trực quan: Thẻ Header trạng thái mạng & bot có pill badge nổi bật `[● ARBITRUM]`, `[● SẴN SÀNG]`, giúp người dùng nắm bắt tình trạng bot ngay trong 0.5 giây đầu tiên.

---

## 3. Caveats (Các điểm cần lưu ý)

1. **Quyền hạn điều tra (Read-only)**: Báo cáo này là kết quả khảo sát và đề xuất thiết kế kiến trúc kỹ thuật. Không có tệp mã nguồn nào của ứng dụng bị sửa đổi trong đợt làm việc này.
2. **Thư viện Base58 và ed25519 cho Solana**:
   - Hiện tại package `internal/keys/` chỉ có secp256k1 và keccak256 cho EVM.
   - Để hỗ trợ Solana (kiểm tra ví Base58, suy địa chỉ từ private key ed25519), Go cần thêm logic Base58 encode/decode và ed25519 (thư viện chuẩn `crypto/ed25519` đã có sẵn trong Go standard library, còn Base58 có thể tự viết một bộ giải mã/mã hoá gọn nhẹ khoảng 50 dòng không cần kéo package ngoài).
3. **Độ phân giải màn hình máy người dùng**:
   - Cửa sổ cài đặt hiện tại đã được tính toán giới hạn chiều cao tối đa không vượt quá 639 px để vừa với màn hình 1366×768 (vùng làm việc 738 px).
   - Khi bổ sung dropdown chọn mạng và nút Tạo token, cần duy trì nguyên tắc bố cục gọn gàng trong `layout.go` (giữ chiều cao form vừa vặn, chỉ cuộn khi màn hình quá nhỏ).

---

## 4. Conclusion (Kết luận & Phương án Kiến trúc Đề xuất)

Hệ thống Go Launcher hiện tại có nền tảng kiến trúc cực kỳ vững chắc, tuân thủ nghiêm ngặt các nguyên tắc hệ thống (Win32 thuần, 0 dependency ngoài, zero-allocation trong vòng lặp message, non-blocking I/O). Việc hiện thực hoá trọn vẹn yêu cầu R1 hoàn toàn khả thi và rõ ràng về mặt kỹ thuật.

### Phương án kiến trúc chi tiết cho R1:

#### A. Kiến trúc Bảng màu & Tái thiết kế Giao diện (Commercial Dark Theme)
Cập nhật `internal/ui/theme.go` sang bảng màu Dark Slate chuẩn công nghiệp:
- `colBg = rgb(0x0E, 0x11, 0x17)`: Nền cửa sổ chính và cửa sổ cài đặt (than chì sâu).
- `colCard = rgb(0x16, 0x1B, 0x22)`: Bề mặt thẻ chứa nội dung (nổi khối nhẹ).
- `colCardEdge = rgb(0x2B, 0x31, 0x3A)`: Viền thẻ tinh tế 1px.
- `colField = rgb(0x1E, 0x24, 0x2C)`: Nền các ô nhập liệu / dropdown combobox.
- `colFieldInk = rgb(0xF0, 0xF6, 0xFC)`: Chữ nhập liệu màu trắng sáng rõ nét.
- `colText = rgb(0xF0, 0xF6, 0xFC)`: Chữ tiêu đề và giá trị chính.
- `colTextMuted = rgb(0x8B, 0x94, 0x9E)`: Chữ nhãn và phụ đề.
- `colPrimary = rgb(0x38, 0xB6, 0xFF)`: Màu nút hành động chính ("Chạy bot", "Áp dụng & Lưu").
- `colSuccess = rgb(0x0E, 0xCB, 0x81)`: Màu đèn bot đang chạy, trạng thái hoàn thành.
- `colDanger = rgb(0xF6, 0x46, 0x5D)`: Màu nút dừng bot, cảnh báo nguy hiểm, lỗi.
- `colAmber = rgb(0xF3, 0xBA, 0x2F)`: Màu cảnh báo, nút "Bật LIVE".
- Bật cờ `DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1)` cho cả hai cửa sổ để thanh tiêu đề Windows đồng bộ màu đen tuyền.

#### B. Thiết kế Bộ chọn Mạng (Network Dropdown Selector)
1. Thêm định nghĩa mạng trong `internal/settings/settings.go`:
   ```go
   type NetworkType string
   const (
       NetworkArbitrum NetworkType = "arbitrum"
       NetworkSolana   NetworkType = "solana"
   )

   type NetworkProfile struct {
       ID          NetworkType
       DisplayName string
       ChainID     string
       DefaultRPC  string
       AddressHint string
   }

   var SupportedNetworks = []NetworkProfile{
       {ID: NetworkArbitrum, DisplayName: "Arbitrum One (ARB)", ChainID: "42161", DefaultRPC: "https://arb1.arbitrum.io/rpc", AddressHint: "0x + 40 ký tự hex"},
       {ID: NetworkSolana, DisplayName: "Solana (SOL)", ChainID: "solana-mainnet", DefaultRPC: "https://api.mainnet-beta.solana.com", AddressHint: "Địa chỉ Base58 (32-44 ký tự)"},
   }
   ```
2. Thêm trường `NETWORK` vào đầu danh sách `Fields`:
   - `Kind: KindChoice`
   - `Choices: []string{"Arbitrum One (ARB)", "Solana (SOL)"}`
   - `CBS_DROPDOWNLIST`: Ngăn tuyệt đối việc gõ tay.
3. Khi người dùng chuyển đổi mạng trên UI:
   - Tự động điền RPC mặc định nếu RPC đang trống hoặc đang dùng RPC mặc định của mạng cũ.
   - Điều chỉnh hàm kiểm tra địa chỉ ví `validateSpecific("WALLET_ADDRESS")`:
     - Nếu Arbitrum: Kiểm tra hex 40 ký tự (`0x...`).
     - Nếu Solana: Kiểm tra Base58 (bộ ký tự `1-9A-HJ-NP-Za-km-z`, độ dài 32..44 byte).
   - Tự động đồng bộ `CHAIN_ID` tương ứng vào danh sách cần ghi của `.env`.

#### C. Thiết kế Bảo mật Khoá riêng Vĩnh viễn (Permanent Masking)
1. Thêm cờ `PermanentMask: true` vào cấu trúc `Field` trong `internal/settings/settings.go` cho trường `PRIVATE_KEY`.
2. Trong `internal/ui/layout.go`:
   - Khi bố trí hàng `PRIVATE_KEY`, bỏ qua việc tạo nút `f%d.show` (không cấp phát toạ độ nút Hiện/Ẩn).
   - Dành không gian bên cạnh ô khoá để hiển thị một nhãn bảo mật dạng badge: `[🔒 ẨN VĨNH VIỄN]`.
3. Trong `internal/ui/settings.go`:
   - Bỏ việc tạo handle nút `showBtns["PRIVATE_KEY"]`.
   - Vô hiệu hoá hoàn toàn đường dẫn hiển thị lại: Trong `onToggleShow()`, nếu `key == "PRIVATE_KEY"` thì lập tức `return`.
   - Trong `setSecretShown()`, nếu `key == "PRIVATE_KEY"`, luôn ép `shown = false` và duy trì `EM_SETPASSWORDCHAR = passwordChar` (●).
   - Khi tải cấu hình lên màn hình, nếu `.env` đã có khoá thì chỉ hiển thị `••••••••` và trạng thái `[Đã thiết lập (Ẩn vĩnh viễn)]`.
   - Nút `[Suy ra]` địa chỉ ví vẫn cho phép người dùng suy địa chỉ từ khoá vừa dán mà không làm lộ ký tự khoá.

#### D. Thiết kế Nút Tạo Dashboard Token (Generate Token)
1. Thêm cờ `HasGenerator: true` vào trường `DASHBOARD_AUTH_TOKEN`.
2. Trong `internal/ui/layout.go`:
   - Bố cục lại hàng `DASHBOARD_AUTH_TOKEN`:
     `[Nhãn: Token dashboard] [Ô nhập 220px] [Nút Tạo 50px] [Nút Hiện/Ẩn 50px] [Trạng thái]`
3. Trong `internal/ui/settings.go`:
   - Đăng ký nút `idBtnGenToken = 2012` với kiểu nút `btnDefault` (owner-draw).
   - Hàm xử lý `onGenerateDashboardToken()`:
     ```go
     func (s *settingsWindow) onGenerateDashboardToken() {
         bytes := make([]byte, 16)
         if _, err := rand.Read(bytes); err != nil {
             s.setMsg("Lỗi sinh số ngẫu nhiên: "+err.Error(), true)
             return
         }
         token := "ath_sec_" + hex.EncodeToString(bytes)
         winapi.SetWindowTextW.Call(s.edits["DASHBOARD_AUTH_TOKEN"], winapi.Ptr(unsafe.Pointer(winapi.UTF16(token))))
         s.dirty.Store(true)
         s.setSecretStatus("DASHBOARD_AUTH_TOKEN", "vừa tạo (chưa lưu)")
         s.setMsg("Đã tạo token Dashboard mới: "+token+" — Hãy bấm 'Áp dụng' để lưu.", false)
     }
     ```
   - Nút `[Hiện/Ẩn]` bên cạnh vẫn cho phép người dùng ẩn/hiện token này để copy vào dashboard web.

#### E. Cơ chế Truyền dữ liệu sang Backend Rust
- Launcher ghi đầy đủ các biến môi trường vào `.env`:
  `NETWORK=arbitrum` (hoặc `solana`)
  `CHAIN_ID=42161` (hoặc `solana-mainnet`)
  `RPC_URL_PRIMARY=...`
  `WALLET_ADDRESS=...`
  `PRIVATE_KEY=...`
  `DASHBOARD_AUTH_TOKEN=...`
  `ALERTS_CHANNEL=telegram`
  `TELEGRAM_BOT_TOKEN=...`
  `TELEGRAM_CHAT_ID=...`
- Khi khởi chạy `ath_bot.exe`, Launcher truyền biến môi trường `ATH_ENV_FILE` trỏ tới tệp `.env` vừa lưu.
- Backend Rust nạp tệp này và áp dụng toàn bộ cấu hình vào engine vận hành.

---

## 5. Verification Method (Phương pháp Kiểm chứng Độc lập)

Người nhận bàn giao hoặc kiểm toán viên có thể kiểm chứng độc lập theo các bước sau:

1. **Kiểm tra biên dịch và test bộ mã Go**:
   - Mở terminal tại `bot_ban_moi/06_ma_van_hanh/shell/`.
   - Sử dụng công cụ Go tại `C:\Users\Admin\go-toolchain\go\bin\go.exe`:
     ```powershell
     & "C:\Users\Admin\go-toolchain\go\bin\go.exe" test ./...
     ```
   - Biên dịch binary GUI:
     ```powershell
     & "C:\Users\Admin\go-toolchain\go\bin\go.exe" build -ldflags "-H=windowsgui" -o bin/ATH-Bot.exe ./cmd/ath-shell
     ```
   - Điều kiện đạt: Biên dịch thành công, không sinh lỗi cú pháp, toàn bộ các bài test logic thuần pass.

2. **Kiểm tra giao diện và bảo mật Private Key trên cửa sổ thật**:
   - Chạy `bin/ATH-Bot.exe`.
   - Bấm nút "Cài đặt" để mở cửa sổ "CÀI ĐẶT — KHOÁ & KẾT NỐI".
   - Kiểm tra ô `PRIVATE_KEY`: Xác nhận **không có nút Hiện/Ẩn** bên cạnh; gõ thử các ký tự, xác nhận hiển thị dạng bullet ●; sau khi lưu và đóng/mở lại, ô hiển thị mask và không có bất kỳ nút nào để lộ lại khoá.
   - Kiểm tra ô `DASHBOARD_AUTH_TOKEN`: Xác nhận có nút `[Tạo]` bên cạnh nút `[Hiện/Ẩn]`. Bấm `[Tạo]`, kiểm tra token ngẫu nhiên mới được điền vào ô tức thì.
   - Kiểm tra ô chọn `NETWORK`: Xác nhận hiển thị Dropdown ComboBox với 2 lựa chọn "Arbitrum One (ARB)" và "Solana (SOL)", không thể gõ tay vào ô này.

3. **Kiểm tra truyền cấu hình sang `ath_bot.exe`**:
   - Lưu cấu hình từ màn Cài đặt.
   - Kiểm tra tệp `.env` tại thư mục chạy: xác nhận các trường `NETWORK`, `CHAIN_ID`, `PRIVATE_KEY`, `DASHBOARD_AUTH_TOKEN` được cập nhật chính xác.
   - Bấm nút "Chạy bot" trên Launcher, mở file log `logs/shell.log` và kiểm tra tiến trình `ath_bot.exe` nhận đúng `ATH_ENV_FILE` và khởi động dịch vụ trên `127.0.0.1:8787`.
