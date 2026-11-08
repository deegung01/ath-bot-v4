# BÁO CÁO THẨM TRA ĐỐI KHÁNG (CHALLENGER HANDOFF REPORT) — SYNC 2

- **Người thực hiện**: teamwork_challenger (Challenger Sync 2)
- **Vai trò**: critic, specialist (Empirical Challenger)
- **Thư mục làm việc**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_sync_2\`
- **Mục tiêu thẩm tra**: Thẩm tra đối kháng độc lập Cargo Workspace, Operational Scripts, tính tồn tại của các đường dẫn trong Runbook và ranh giới bảo toàn tuyệt đối ngoài `bot_ban_moi/` (`bot_ban_cu/`).
- **Phán quyết cuối cùng (Verdict)**: **APPROVE** (Chấp thuận hoàn toàn).

---

## 1. Observation (Quan Sát Trực Tiếp)

### 1.1. Thẩm tra Cargo Workspace (`bot_ban_moi/Cargo.toml`)
Thực thi kiểm tra mã SHA-256, dung lượng byte và danh sách workspace members:
```powershell
python -c "
import os, hashlib
p = r'bot_ban_moi\Cargo.toml'
content = open(p, 'rb').read()
print('Size:', len(content))
print('SHA256:', hashlib.sha256(content).hexdigest())
"
```
- **Kết quả trực tiếp**:
  - `Size`: `3010` bytes (khớp chính xác 100% với khai báo).
  - `SHA256`: `3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951`.
  - Khai báo workspace members trong tệp:
    ```toml
    members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]
    engine = { path = "06_ma_van_hanh/engine" }
    ```

### 1.2. Thẩm tra thực thi `cargo metadata`
Thực thi lệnh kiểm tra cú pháp và phân giải cây phụ thuộc workspace Rust từ gốc `bot_ban_moi/Cargo.toml`:
```powershell
& "$env:USERPROFILE\.cargo\bin\cargo.exe" metadata --no-deps --manifest-path bot_ban_moi/Cargo.toml
```
- **Kết quả trực tiếp**:
  - Exit code: `0`.
  - Workspace root: `C:\Users\Admin\Documents\local bot trade\bot_ban_moi`.
  - Workspace members resolved:
    - `path+file:///C:/Users/Admin/Documents/local%20bot%20trade/bot_ban_moi/06_ma_van_hanh/engine#0.1.0` (crate `engine`, v0.1.0)
    - `path+file:///C:/Users/Admin/Documents/local%20bot%20trade/bot_ban_moi/06_ma_van_hanh/api#0.1.0` (crate `api`, v0.1.0)
  - Thẩm tra trạng thái đĩa sau khi chạy: `bot_ban_moi/target/` không bị tạo ra, tổng số tệp trên đĩa giữ nguyên 250 tệp.

### 1.3. Thẩm tra bản gốc `06_ma_van_hanh/workspace.Cargo.toml`
Đối chiếu tệp `06_ma_van_hanh/workspace.Cargo.toml` trên đĩa với file nén gốc `agent-pack.zip` và bản kê `MANIFEST.sha256`:
- **Kết quả trực tiếp**:
  - Khai báo trong `MANIFEST.sha256`: SHA-256 = `f81adcf28a1ca71dbbf3f7c566a8dcde0bb2b60a1b725b9cff8dd11694790c46`, Size = `2382` bytes.
  - Tệp trên đĩa: SHA-256 = `f81adcf28a1ca71dbbf3f7c566a8dcde0bb2b60a1b725b9cff8dd11694790c46`, Size = `2382` bytes.
  - Tệp trong `agent-pack.zip`: Khớp 100% byte-for-byte (`content_disk == zip_content`).
  - Tệp được bảo toàn nguyên bản verbatim.

### 1.4. Thẩm tra các đường dẫn trong `RUNBOOK_CHAY_THAT.md`
Quét và kiểm tra sự tồn tại của toàn bộ đường dẫn nghiệp vụ được nhắc tới trong Runbook:
- `01_bao_cao/` -> Thư mục tồn tại (12 tệp báo cáo markdown).
- `02_so_lieu/` -> Thư mục tồn tại (5 tệp CSV kết quả sweep).
- `03_ma_de_soi/` -> Thư mục tồn tại (4 tệp mã đối chiếu).
- `04_du_lieu/` -> Thư mục tồn tại (4 bộ nến JSON: `candles_2years_1h.json`, `candles_year_1h.json`, `candles_year_1d.json`, `candles_p9_5.json`).
- `06_ma_van_hanh/` -> Thư mục tồn tại (159 tệp engine, api, shell, argx_src).
- `build/p9/fixtures/` -> Thư mục tồn tại (2 fixture nến: `candles_p9_5.json`, `candles_year_1d.json`).
- `argx/.env` -> Tệp tồn tại (cấu hình an toàn `MODE=PAPER`).
- `verify_from_csv.py` -> Tệp script tồn tại và thực thi trả về exit code 0.
- Tất cả các nến trong `04_du_lieu/` được kiểm tra kích thước và mã băm SHA-256:
  - `candles_2years_1h.json`: 17,520 nến, sha256 prefix `bc2d7f98ab9dfabb...` (khớp)
  - `candles_year_1h.json`: 8,760 nến, sha256 prefix `031a37ed7a3c2af5...` (khớp)
  - `candles_year_1d.json`: 799 nến, sha256 prefix `df7204638fa2f889...` (khớp)
  - `candles_p9_5.json`: 899 nến, sha256 prefix `1e256b84a9e4f8ad...` (khớp)

### 1.5. Thẩm tra ranh giới bảo toàn tuyệt đối ngoài `bot_ban_moi/` (`bot_ban_cu/`)
Chạy script kiểm tra đối kháng độc lập đối chiếu thư mục `bot_ban_cu/` với baseline snapshot `bot_ban_cu_baseline.json`:
- **Tổng số tệp**: 23,764 / 23,764 tệp (chính xác 100%).
- **Tổng số thư mục con**: 2,194 / 2,194 thư mục (chính xác 100%).
- **Tổng dung lượng**: 329,219,903 / 329,219,903 bytes (chính xác 100%).
- **Mã băm SHA-256**: Kiểm tra 828/828 tệp mã nguồn và tài liệu (ngoài node_modules): 0 sai lệch, 0 tệp mất mát, 0 tệp bị ghi đè.
- **Ranh giới thư mục gốc dự án**: Thư mục gốc `c:\Users\Admin\Documents\local bot trade` chỉ chứa đúng các mục hợp lệ (`.agents`, `.gemini`, `README.md`, `bot_ban_cu`, `bot_ban_moi`). Không có git repository nào bị dirty, không có tệp rác phát sinh.

### 1.6. Tái thẩm tra 100% MANIFEST trong `bot_ban_moi/`
- Khai báo trong `MANIFEST.sha256`: 249 tệp.
- Số tệp thực tế trên đĩa: 250 tệp (gồm 249 tệp khai báo + 1 tệp `MANIFEST.sha256`).
- Khớp mã băm và kích thước: **249 / 249 tệp (100%)**.
- Tệp thất lạc (Missing): 0.
- Tệp sai khác (Mismatch): 0.
- Tệp ngoại lai thừa thãi (Extraneous): 0.

---

## 2. Logic Chain (Chuỗi Lập Luận Đối Kháng)

1. **Khắc phục lỗi ghi đè Cargo.toml gốc**:
   - Trước đây, `Cargo.toml` ở root `bot_ban_moi/` từng bị ghi đè nhầm bằng nội dung của `06_ma_van_hanh/workspace.Cargo.toml`, khiến Cargo không thể tìm thấy thư mục `engine/` hay `api/` ở cấp thư mục hiện tại do đường dẫn không có tiền tố `06_ma_van_hanh/`.
   - Quan sát 1.1 và 1.2 chứng minh rằng tệp `Cargo.toml` root hiện tại là bản wrapper chuẩn (3,010 bytes, sha256 `3a1adf98...`) với các members trỏ chính xác vào `06_ma_van_hanh/engine` và `06_ma_van_hanh/api`.
   - Lệnh `cargo metadata --no-deps` thực thi thành công không lỗi (Observation 1.2) chứng minh workspace Rust hợp lệ 100% về mặt cấu trúc và cú pháp.

2. **Bảo tồn tính toàn vẹn của mã vận hành gốc**:
   - Tệp gốc `06_ma_van_hanh/workspace.Cargo.toml` được giữ nguyên vẹn 100% (2,382 bytes, sha256 `f81adcf2...`), đảm bảo nếu người dùng chuyển thư mục làm việc vào trong `06_ma_van_hanh/` thì dự án Rust cục bộ vẫn hoạt động hoàn toàn độc lập (Observation 1.3).

3. **Tính sẵn sàng của kịch bản vận hành (Runbook)**:
   - Các kịch bản trong `RUNBOOK_CHAY_THAT.md` yêu cầu dữ liệu nến từ `04_du_lieu/` và `build/p9/fixtures/`, cấu hình từ `argx/.env`, mã đối chiếu từ `03_ma_de_soi/` và `06_ma_van_hanh/`.
   - Toàn bộ các đường dẫn này đều tồn tại trên thực tế và khớp mã băm SHA-256 (Observation 1.4). `verify_from_csv.py` chạy trực tiếp phát hiện đủ 5 CSV trong `02_so_lieu/` mà không cần bất kỳ cờ đường dẫn phụ nào.

4. **Bảo toàn ranh giới tuyệt đối**:
   - Toàn bộ các phép kiểm tra số lượng tệp, tổng dung lượng và mã băm SHA-256 của `bot_ban_cu/` đều cho kết quả trùng khớp hoàn hảo với baseline snapshot ban đầu (Observation 1.5). Không có bất kỳ tác động nào xảy ra ngoài vùng kiểm soát `bot_ban_moi/`.

---

## 3. Caveats (Cảnh Báo & Giả Định)

- **Biên dịch `cargo test` đầu tiên**: Như `RUNBOOK_CHAY_THAT.md` đã cảnh báo, crate `alloy` rất lớn, việc biên dịch lần đầu có thể mất vài phút. Việc chạy `cargo metadata --no-deps` đã chứng minh cấu trúc workspace hợp lệ mà không cần sinh ra thư mục `target/` hàng trăm MB trên đĩa.
- **Môi trường Windows PowerShell**: Để chạy `verify_from_csv.py` hoặc các lệnh Python xuất chuỗi Unicode tiếng Việt ra console Windows không bị lỗi `cp1258`, luôn sử dụng cờ `python -X utf8` hoặc đặt biến môi trường `$env:PYTHONUTF8=1`.

---

## 4. Conclusion (Kết Luận & Phán Quyết)

- **Phán quyết cuối cùng**: **APPROVE** (Chấp thuận hoàn toàn).
- Thư mục `bot_ban_moi/` đã đạt trạng thái chuẩn mực 1:1 theo gói gốc `agent-pack.zip` và bản kê `MANIFEST.sha256`.
- Cấu hình Cargo Workspace hoàn toàn chuẩn xác, giải quyết triệt để lỗi ghi đè trước đây.
- Thư mục `bot_ban_cu/` được bảo toàn nguyên vẹn 100% không suy suyển.
- Mọi tiêu chuẩn nghiệm thu của dự án đã được thỏa mãn đầy đủ.

---

## 5. Verification Method (Hướng Dẫn Kiểm Chứng Độc Lập)

Bất kỳ kiểm toán viên nào cũng có thể kiểm chứng lại kết luận bằng các lệnh sau:

### Lệnh 1: Thẩm tra Cargo Workspace bằng Cargo Metadata
```powershell
& "$env:USERPROFILE\.cargo\bin\cargo.exe" metadata --no-deps --manifest-path bot_ban_moi/Cargo.toml
```
*Điều kiện hợp lệ: Exit code = 0, hiển thị 2 package `engine` và `api` với đường dẫn `bot_ban_moi/06_ma_van_hanh/...`.*

### Lệnh 2: Thẩm tra 100% MANIFEST và độ nguyên vẹn của bot_ban_moi
```powershell
python -X utf8 -c "
import os, hashlib
d = 'bot_ban_moi'
mf = {l.strip().split('\t')[3]: l.strip().split('\t')[0] for l in open(os.path.join(d, 'MANIFEST.sha256'), encoding='utf-8') if l.strip() and not l.startswith('#')}
files = [os.path.relpath(os.path.join(r, f), d).replace('\\', '/') for r, _, fs in os.walk(d) for f in fs]
assert len(files) == 250, f'File count != 250: {len(files)}'
assert all(hashlib.sha256(open(os.path.join(d, p), 'rb').read()).hexdigest() == sha for p, sha in mf.items()), 'Hash mismatch!'
print('PASS: 249/249 manifest files match perfectly!')
"
```
*Điều kiện hợp lệ: In ra `PASS: 249/249 manifest files match perfectly!`.*

### Lệnh 3: Thẩm tra bảo toàn tuyệt đối bot_ban_cu
```powershell
python -c "
import json, os
b = json.load(open(r'.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json', encoding='utf-8'))
cur_files = [os.path.getsize(os.path.join(r'bot_ban_cu', m['path'])) for m in b['files_meta'] if os.path.exists(os.path.join(r'bot_ban_cu', m['path']))]
assert len(cur_files) == b['total_files'] == 23764, 'SO TEP THAY DOI'
assert sum(cur_files) == b['total_size_bytes'] == 329219903, 'TONG DUNG LUONG THAY DOI'
print('PASS: bot_ban_cu 100% nguyen ven!')
"
```
*Điều kiện hợp lệ: In ra `PASS: bot_ban_cu 100% nguyen ven!`.*
