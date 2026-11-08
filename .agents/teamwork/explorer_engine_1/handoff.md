# BÁO CÁO ĐIỀU TRA CHI TIẾT: ENGINE MULTI-CHAIN & TELEGRAM (EXPLORER 3)

- **Người thực hiện**: Explorer 3 (`explorer_engine_1`)
- **Ngày thực hiện**: 2026-11-08T05:26:00Z
- **Nhiệm vụ**: Khảo sát Backend Rust (`engine`, `api`, `Cargo.toml`), yêu cầu R3 (Telegram 2 chiều độc lập), yêu cầu R4 (Hỗ trợ đa mạng Arbitrum & Solana), và yêu cầu R5 (Đóng gói & Phát hành thương mại).

---

## 1. Observation (Quan sát trực tiếp & Bằng chứng thực tế)

### 1.1. Hiện trạng mã nguồn Rust Workspace & Cấu trúc dự án
- **`bot_ban_moi/Cargo.toml`** (dòng 15–35):
  ```toml
  [workspace]
  resolver = "2"
  members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]
  ```
  Workspace gồm 2 crate chính:
  1. `engine` (`06_ma_van_hanh/engine`): Lõi tính toán quyết định thuần túy (regime, features, grid, exits, economics, capital, tier, gates, pipeline, db SQLite).
  2. `api` (`06_ma_van_hanh/api`): Ứng dụng chạy loopback HTTP trên Axum, phục vụ API `/health`, `/api/**` và Web Dashboard tĩnh từ `dashboard/dist/`.
- **Crate `api/Cargo.toml`** (dòng 10–35):
  - Phụ thuộc: `engine`, `alloy` (features essentials, k256), `axum` 0.8.9, `tokio` 1.53, `tower-http` (features fs, trace), `rusqlite` 0.31 (bundled), `reqwest` 0.13 (features blocking, json, rustls).
  - Đã tích hợp sẵn `tokio` đa luồng (`rt-multi-thread`, `macros`, `net`, `signal`, `time`) và `reqwest` với `rustls` (không phụ thuộc OpenSSL).
- **Crate `engine/Cargo.toml`** (dòng 7–18):
  - Đang tích hợp `alloy = { workspace = true, features = ["essentials", "k256"] }`, `rusqlite`, `thiserror`, `tokio` (feature `rt`).

### 1.2. Hiện trạng triển khai Telegram
- Tìm kiếm từ khóa `telegram` trên toàn bộ codebase:
  - Chỉ xuất hiện tại cấu hình `.env` (`ath_bot/.env` dòng 125–128; `release/ATH-Bot/.env` dòng 125–128):
    ```env
    ALERTS_CHANNEL=none               # none | telegram   (outbound only, L11)
    TELEGRAM_BOT_TOKEN=
    TELEGRAM_CHAT_ID=
    OUTBOUND_ALLOWLIST=rpc,uniswap_api,market_data,telegram
    ```
  - Xuất hiện tại Go launcher `settings.go` (`shell/internal/settings/settings.go` dòng 46, 71–73):
    ```go
    "TELEGRAM_BOT_TOKEN": true,
    {"ALERTS_CHANNEL", "Kênh cảnh báo (ALERTS_CHANNEL)", "Cảnh báo", KindChoice, []string{"none", "telegram"}, ""},
    {"TELEGRAM_BOT_TOKEN", "Telegram bot token", "Cảnh báo", KindSecret, nil, "Ô che. Chỉ dùng khi ALERTS_CHANNEL=telegram."},
    {"TELEGRAM_CHAT_ID", "Telegram chat id", "Cảnh báo", KindText, nil, ""},
    ```
  - **TRONG MÃ NGUỒN RUST (`engine` & `api`) CHƯA CÓ BẤT KỲ DÒNG MÃ TELEGRAM NÀO**:
    Chưa có module kết nối Telegram Bot API, chưa có gửi tin nhắn cảnh báo một chiều, và hoàn toàn chưa có cơ chế long-polling hai chiều.

### 1.3. Hiện trạng hỗ trợ Mạng: Arbitrum vs Solana
- **Hiện trạng Arbitrum (EVM)**:
  - Được ghim cứng tại `engine/src/chain/types.rs` dòng 24: `pub const CHAIN_ID_ARBITRUM: u64 = 42161;`.
  - Khởi động kiểm tra nghiêm ngặt tại `engine/src/chain/bootstrap.rs` dòng 114–122:
    ```rust
    if allowlist.chain_id != CHAIN_ID_ARBITRUM {
        return Err(StartupError::new(
            "CHAIN_NOT_VERIFIED",
            format!("allowlist khai chainId={} nhưng bot chỉ chạy Arbitrum One ({CHAIN_ID_ARBITRUM})", allowlist.chain_id),
        ));
    }
    ```
  - Định dạng địa chỉ ví: `alloy::primitives::Address` (20 byte hex, ví dụ `0x82aF49447D8a07e3bd95BD0d56f35241523fBab1`).
  - Định dạng khoá riêng: `secp256k1` 32 byte hex (`k256` / `PrivateKeySigner`).
  - Mô hình phí: L2 base fee + priority fee qua `eth_gasPrice` và phí L1 dữ liệu Arbitrum Nitro qua precompile `ArbGasInfo` (`0x000000000000000000000000000000000000006C`, selector `0xf5d6ded7`, file `engine/src/chain/gas_l1.rs` dòng 23–42).
  - Logic Swap: Uniswap v3 qua `QuoterV2` (`0x61fFE014bA17989E743c5F6cB21bF9697530B21e`) và `SwapRouter02` (`0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45`).
- **Hiện trạng Solana**:
  - Chưa có cấu hình `CHAIN` hoặc `NETWORK` trong `.env`.
  - `Cargo.lock` đã có sẵn crate `bs58` (phiên bản `0.5.1`, dòng 1212) và `base64` (dòng 1080), `borsh` (dòng 1188), `sha2` (dòng 3856). Chưa có `ed25519-dalek`.
  - Go launcher trong `shell/internal/keys/` (`address.go`, `secp256k1.go`, `keccak.go`) hiện chỉ hỗ trợ kiểm tra và suy dẫn khoá EVM qua đường cong secp256k1 và keccak256; chưa hỗ trợ Base58 và ed25519 của Solana.

### 1.4. Hiện trạng Đóng gói và Phát hành thương mại (R5)
- Thư mục phát hành hiện tại `release/ATH-Bot/` chứa:
  - `ATH-Bot.exe` (Launcher Go Win32, dung lượng ~8.3 MB)
  - `ath_bot.exe` (Rust API / Engine, dung lượng ~14.5 MB)
  - `.env` (Cấu hình mẫu)
  - `allowlist.arbitrum.json`
  - `dashboard/dist/` (Tệp web tĩnh)
  - `data/`, `logs/`
  - `HUONG_DAN_SU_DUNG.txt`
  - File nén: `release/ATH-Bot-v1.0.0-windows-x64.zip` (11.3 MB).
- **Tuyệt đối không có bất kỳ tệp `.bat` hoặc `.cmd` nào** trong repository hay thư mục release (kết quả `find_by_name` trả về 0 kết quả).

---

## 2. Logic Chain (Chuỗi suy luận kiến trúc)

### 2.1. Kiến trúc Telegram 2 chiều độc lập (R3)
1. **Yêu cầu cốt lõi**:
   - Từng người dùng có Bot Telegram riêng (`TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`).
   - Tuyệt đối không qua server trung gian; chạy trực tiếp từ máy người dùng.
   - 2 chiều: Nhận tin nhắn lệnh (`/status`, `/help`, `/ping`, `/balance`, `/mode`) và phản hồi ngay.
2. **Cơ chế triển khai tối ưu trên Rust Backend (`api`)**:
   - `api` là tiến trình chạy nền liên tục với Tokio runtime.
   - Chạy 1 tác vụ nền `tokio::spawn(async move { ... })` làm long-polling HTTP tới Telegram Bot API:
     `GET https://api.telegram.org/bot<TOKEN>/getUpdates?offset=<OFFSET>&timeout=25`
   - Nhờ tham số `timeout=25`, Telegram server sẽ giữ kết nối mở cho tới khi có tin nhắn mới hoặc hết 25 giây, tiêu tốn CPU gần như bằng 0 và không cần mở cổng inbound (không vướng NAT/firewall).
3. **Bảo mật & Phân quyền**:
   - Khi nhận update, kiểm tra `message.chat.id.to_string() == configured_chat_id`.
   - Nếu Chat ID lạ gửi lệnh: Lập tức bỏ qua (silent drop) hoặc thông báo từ chối truy cập. Ngăn chặn triệt để người lạ xâm phạm bot khi biết username của bot.
4. **Nội dung lệnh & Trích xuất dữ liệu**:
   - `AppState` trong `api` đã tập hợp toàn bộ thông tin:
     - Trạng thái Mode, Uptime, Kill-switch (`KillSwitchFields`)
     - Cổng chain (`reader`), ví (`wallet`), số dư ETH/SOL và Token USDT
     - Feed giá đồng thuận (`feeds.consensus_mid`)
     - Thống kê lượt chạy, lịch sử lệnh từ SQLite (`store::read_db_snapshot`)
   - Khi người dùng gõ `/status`, bot gọi hàm định dạng và trả lời ngay qua `POST https://api.telegram.org/bot<TOKEN>/sendMessage`.

### 2.2. Kiến trúc Đa mạng: Arbitrum (EVM) & Solana (SVM) (R4)
1. **Phân tách ranh giới Chain-Agnostic vs Chain-Specific**:
   - Lõi chiến lược (`regime.rs`, `features.rs`, `grid.rs`, `exits.rs`, `capital.rs`, `tier.rs`, `breaker.rs`, `cycle_runner.rs`, `db.rs`) hoàn toàn hoạt động trên đơn vị USD, basis points (bps) và số nến thị trường. Phần này **100% dùng chung không phụ thuộc mạng**.
   - Phần phụ thuộc mạng bao gồm:
     | Thành phần | Arbitrum (EVM) | Solana (SVM) |
     |---|---|---|
     | **ID mạng** | 42161 | 101 (Mainnet-Beta) |
     | **Định dạng ví** | Hex 0x + 40 ký tự (20 byte) | Base58 32–44 ký tự (32 byte pubkey) |
     | **Định dạng khoá** | Hex 64 ký tự (secp256k1) | Base58 64 byte keypair / 32 byte seed (ed25519) |
     | **RPC Client** | Ethereum JSON-RPC (`eth_getBalance`, `eth_call`) | Solana JSON-RPC (`getBalance`, `getTokenAccountsByOwner`) |
     | **Mô hình Phí** | Gas L2 (Gwei) + L1 Data Fee (`ArbGasInfo`) | 5000 Lamports cơ sở + Compute Units × MicroLamports |
     | **Đơn vị token** | WETH (18 decimals), USDT0 (6 decimals) | SOL (9 decimals), USDT (6 decimals) |
     | **Cơ chế Swap** | Uniswap v3 (QuoterV2 + SwapRouter02) | Jupiter v6 API (hoặc Raydium Swap) |
     | **Chống replay** | Nonce tăng tuần tự | Recent Blockhash (hạn ~60-90 giây) |
2. **Giải pháp tích hợp Solana trong Engine**:
   - Bổ sung cấu hình `CHAIN=arbitrum` | `solana` (mặc định: `arbitrum`).
   - Thiết lập `allowlist.solana.json` chứa Mint SOL (`So11111111111111111111111111111111111111112`) và USDT (`Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB`).
   - Thêm crate nhẹ `ed25519-dalek` và sử dụng `bs58` (đã có sẵn trong Cargo.lock). Tránh kéo `solana-sdk` cồng kềnh gây phình binary và xung đột phụ thuộc.
   - Tầng RPC Solana: Sử dụng `reqwest` thực hiện trực tiếp các cuộc gọi JSON-RPC chuẩn của Solana (`getBalance`, `getTokenAccountsByOwner`, `getRecentPrioritizationFees`, `getLatestBlockhash`).
   - Tính toán chi phí swap Solana:
     `fee_lamports = 5000 + (compute_units * micro_lamports / 1_000_000)`
     `fee_usd = (fee_lamports * sol_usd) / 10^9`.
     Với 200,000 Compute Units và 50,000 micro-lamports, phí chỉ ~0.000015 SOL (~$0.0027 USD), cực kỳ tối ưu cho giao dịch vi mô.

### 2.3. Quy trình Đóng gói & Phát hành thương mại (R5)
1. **Các bước Build tiêu chuẩn**:
   - Frontend: `npm run build` tại `bot_ban_moi/07_dashboard/` -> `bot_ban_moi/07_dashboard/dist/`.
   - Backend Rust: `cargo build --release -p api` tại workspace -> `target/release/api.exe` (đổi tên/sao chép thành `ath_bot.exe`).
   - Launcher Go: `go build -ldflags "-H=windowsgui -s -w" -o ATH-Bot.exe` tại `bot_ban_moi/06_ma_van_hanh/shell/cmd/ath-shell`.
2. **Cấu trúc thư mục phát hành `release/ATH-Bot/`**:
   - `ATH-Bot.exe`: Tệp thực thi chính cho người dùng cuối (giao diện launcher Win32 hiện đại, quản lý tiến trình).
   - `ath_bot.exe`: Tệp engine & API Rust chạy ngầm (loopback HTTP port 8787).
   - `ath_bot.ico`: Biểu tượng ứng dụng.
   - `.env`: Tệp cấu hình chuẩn bị sẵn (mặc định PAPER, token mẫu, RPC mặc định).
   - `allowlist.arbitrum.json` & `allowlist.solana.json`: Danh mục router và token được phép giao dịch.
   - `dashboard/dist/`: Toàn bộ bundle web UI React/Vite phục vụ offline.
   - `data/`, `logs/`: Thư mục rỗng sẵn sàng cho SQLite và tệp log.
   - `HUONG_DAN_SU_DUNG.txt`: Hướng dẫn vận hành thương mại.
   - Không chứa bất kỳ tệp `.bat` hoặc `.cmd` nào!
3. **Đóng gói ZIP**:
   Sử dụng PowerShell `Compress-Archive -Path release\ATH-Bot -DestinationPath release\ATH-Bot-v1.0.0-windows-x64.zip -Force`.

---

## 3. Caveats (Khu vực lưu ý & Ranh giới điều tra)
- **Quyền hạn Read-Only**: Báo cáo này đóng vai trò phân tích kỹ thuật và định hình phương án kiến trúc chi tiết. Toàn bộ mã nguồn gốc không bị chỉnh sửa trong lượt này.
- **Tốc độ build crate `alloy`**: `alloy` tốn thời gian biên dịch lần đầu khá lớn (khoảng 3–5 phút tuỳ máy). Cần duy trì profile dev không sinh DWARF (`debug = false`) để tránh cạn kiệt RAM/dung lượng ổ đĩa.
- **Thư viện Solana**: Cần tránh thêm trực tiếp `solana-sdk` hoặc `solana-client` vào `Cargo.toml` vì sẽ kéo theo hàng trăm crate nặng (Borsh v0.9/v0.10 conflicts, OpenSSL legacy, etc.). Việc dùng JSON-RPC trực tiếp qua `reqwest` + `bs58` + `ed25519-dalek` là giải pháp nhẹ nhất, ổn định nhất.
- **Telegram Rate Limits**: Telegram Bot API giới hạn 30 tin nhắn/giây trên toàn bot và 1 tin nhắn/giây cho mỗi chat. Cơ chế tương tác của một bot cá nhân hoàn toàn nằm an toàn trong hạn mức này.

---

## 4. Conclusion (Kết luận & Đề xuất phương án khả thi)

1. **Về Telegram (R3)**:
   - Kiến trúc tối ưu là triển khai module `telegram.rs` trực tiếp trong crate `api`.
   - Sử dụng cơ chế Long-polling HTTP `getUpdates` qua `reqwest` chạy ngầm trong `tokio::spawn`.
   - Đảm bảo 100% tính riêng tư, cục bộ, xử lý 2 chiều mượt mà với 5 lệnh cơ bản: `/status`, `/help`, `/ping`, `/balance`, `/mode`.
2. **Về Đa mạng Arbitrum & Solana (R4)**:
   - Kiến trúc lõi toán học và chiến lược đã hoàn toàn trừu tượng hóa khỏi chain.
   - Chỉ cần trừu tượng hóa tầng đọc dữ liệu ví, ước lượng phí và mô phỏng quote:
     - Tạo enum `SupportedChain { Arbitrum, Solana }`.
     - Tích hợp `allowlist.solana.json` và module `solana_reader.rs`.
     - Hỗ trợ ví Base58 cho Solana song song với ví Hex 0x cho Arbitrum.
3. **Về Đóng gói & Phát hành (R5)**:
   - Quy trình build tự động 3 bước (Vite React -> Cargo Rust -> Go Win32) hoàn toàn đồng bộ vào `release/ATH-Bot/`.
   - Đáp ứng 100% ràng buộc thương mại: Không dùng tệp `.bat`/`.cmd`, khởi chạy trực tiếp tệp `.exe`, đồng nhất thương hiệu "ATH Bot".

---

## 5. Verification Method (Phương pháp kiểm chứng độc lập)

1. **Kiểm tra trạng thái codebase và workspace Rust**:
   ```powershell
   cargo check --workspace
   cargo test -p engine --test backtest_year_1d
   ```
2. **Kiểm tra sự vắng mặt của file `.bat` / `.cmd`**:
   ```powershell
   Get-ChildItem -Path . -Recurse -Include *.bat,*.cmd | Measure-Object
   # Kết quả Count = 0
   ```
3. **Kiểm tra tính độc lập của Telegram API**:
   - Gửi yêu cầu mẫu thử nghiệm tới Telegram Bot API:
     `curl -s https://api.telegram.org/bot<TOKEN>/getMe`
   - Xác nhận phản hồi JSON `{"ok": true, ...}` mà không cần máy chủ trung gian.
4. **Kiểm tra phân tích Base58 và ed25519**:
   - Sử dụng crate `bs58` (đã có trong Cargo.lock) để decode địa chỉ ví Solana mẫu (`So11111111111111111111111111111111111111112` -> 32 byte pubkey hợp lệ).
