# shell/ — VỎ PHẦN MỀM ATH Bot (Go 1.22.5, Win32 thuần)

Vỏ để chủ dự án **mở lên là dùng**: mở dashboard localhost bằng một nút, chạy/dừng nhân bot PAPER,
nhìn đèn trạng thái, và có màn **"Cài đặt / Khoá & kết nối"** để nhập khoá + cấu hình ghi vào `argx/.env`.

- **Không có module ngoài**: chỉ `stdlib` + `syscall` gọi trực tiếp user32/gdi32/shell32/comctl32.
  ⇒ `go build` chạy được **offline**, không kéo runtime nào, không tải gì lúc chạy.
- Nhân bot **KHÔNG bị viết lại**: vỏ chỉ `spawn node dist/src/cli/paper.js` và mở trình duyệt tới
  `http://127.0.0.1:<DASHBOARD_PORT>` (đọc từ `argx/.env`, không hardcode).

## Build

```bash
export PATH="$HOME/go-toolchain/go/bin:$PATH"     # Go 1.22.5 nằm ở ~/go-toolchain (không cài system-wide)
cd shell
go build ./...            # kiểm tra biên dịch mọi package
go test ./...             # test phần logic thuần (đọc .env, dựng URL, suy trạng thái bot, khoá↔ví)
bash scripts/build.sh     # ⇒ shell/bin/argx-shell.exe  (GUI, ~5,5 MB)
```

`scripts/build.sh` cũng dựng `bin/argx-drive.exe` — công cụ **chẩn đoán/điều khiển cửa sổ** dùng khi cần
bằng chứng "chạy thật" mà không có chuột (dump control, ping luồng UI, bấm nút bằng chuột thật).

## Chạy

```bash
shell/bin/argx-shell.exe                     # tự tìm gốc dự án (thư mục chứa argx/.env)
shell/bin/argx-shell.exe --root C:\\duong\\dan\\du-an
shell/bin/argx-shell.exe --print-config       # in MODE/DASHBOARD_URL (KHÔNG in bí mật) rồi thoát
```

Cửa sổ chính có: **Mở dashboard** · **Chạy bot** / **Dừng bot** · **Làm mới** ·
**Cài đặt / Khoá & kết nối** · **Thoát (tắt cả hai)**; đèn trạng thái (ô màu xanh/đỏ/xám) +
MODE · tier · equity · lượt chạy gần nhất; vùng log (đuôi `argx/data/logs/paper.log` + đầu ra của
tiến trình do vỏ chạy).

## Bất biến an toàn (đọc trước khi sửa)

1. **Không ký, không phát.** Vỏ không có đường nào gửi giao dịch; nó chỉ spawn CLI PAPER và mở URL.
2. **Dashboard CHỈ loopback.** Host trong `.env` không phải loopback ⇒ vỏ TỪ CHỐI mở (L5).
3. **Khoá riêng**: chỉ vào ô CHE → `argx/.env`; không log, không clipboard, không thông báo lỗi,
   không hiện lại giá trị (chỉ 4 ký tự cuối). Trước khi ghi phải **kiểm khoá ↔ ví khớp**; không khớp
   ⇒ **không ghi gì**. Xem `internal/settings/settings.go`.
4. **Ghi `.env`**: sao lưu `.env.bak.<timestamp>` + ghi **nguyên tử** (file tạm cùng thư mục → rename).
5. **Tiến trình con** nằm trong job object `KILL_ON_JOB_CLOSE` ⇒ vỏ thoát là con bị tắt theo (không để
   lại `node.exe` mồ côi).

## Cấu trúc

| đường dẫn | việc |
|---|---|
| `cmd/argx-shell` | điểm vào, cờ dòng lệnh, log ra `bin/logs/shell.log`, bắt panic |
| `cmd/argx-drive` | công cụ chẩn đoán/điều khiển cửa sổ (dump/ping/click/type/rect) |
| `cmd/probe2`, `cmd/probe3` | ĐỐI CHỨNG tối giản khi nghi "cửa sổ đứng" (xem `build/p8/notes_shell.md`) |
| `internal/envfile` | đọc/ghi `.env` theo ĐÚNG ngữ nghĩa `argx/src/config/load.ts` |
| `internal/settings` | danh mục trường, kiểm tra trước khi ghi, checklist "Bật LIVE" |
| `internal/keys` | keccak-256 + secp256k1 (suy địa chỉ từ khoá, so khớp ví) |
| `internal/botstate` | suy đèn trạng thái từ `.env` + báo cáo + log (không bịa số) |
| `internal/dashurl` | dựng URL dashboard (loopback-only) |
| `internal/procs` | spawn/dừng tiến trình con + job object |
| `internal/chaincheck` | `eth_getCode` (chỉ địa chỉ CÔNG KHAI) để biết ví EOA/hợp đồng/EIP-7702 |
| `internal/winapi` | bọc Win32 bằng `syscall` |
| `internal/ui` | cửa sổ chính + màn cài đặt |

## Ghi chú đã đo (máy operator 1366x768, 4 GB RAM)

- `.exe` GUI: **5.558.272 byte** (~5,3 MB) · công cụ chẩn đoán `argx-drive.exe`: 2.101.760 byte.
- RAM khi mở: **15,4 MB working set / 15,6 MB private** (mục tiêu < 60 MB); `tasklist` các lần khác 12,9–21,4 MB.
- Thời gian mở (đo TRONG app, 7 lần): **116 · 143 · 203 · 209 · 222 · 231 · 272 ms**; đo từ ngoài bằng PowerShell
  `Start-Process` + chờ `MainWindowHandle`: **887 ms / 1.572 ms** (bao gồm cả chi phí của PowerShell).
- **Giám sát khởi động mặc định BẬT** (`--no-supervise` để tắt): máy này có lỗi desktop/DWM làm cửa sổ GUI
  đôi khi ĐỨNG VĨNH VIỄN khi mới mở (tái hiện được cả với app GUI tối giản — xem `build/p8/notes_shell.md` §B3);
  giám sát chạy lại tiến trình con nếu cửa sổ không phản hồi. Đo 8 lần mở: 8/8 cuối cùng đều dùng được.
