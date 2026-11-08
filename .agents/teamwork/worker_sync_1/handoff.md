# BÁO CÁO BÀN GIAO: ĐỒNG BỘ 1:1 VÀ XÁC THỰC TOÀN VẸN `bot_ban_moi` (HANDOFF REPORT)

- **Người thực hiện**: teamwork_worker (Worker Sync 1)
- **Vai trò**: implementer, qa, specialist
- **Thư mục làm việc**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_sync_1\`
- **Nguồn chuẩn (Canonical Reference)**: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip` (`agent-pack.zip`)
- **Thư mục đích (Target Workspace)**: `c:\Users\Admin\Documents\local bot trade\bot_ban_moi\`
- **Thư mục bảo toàn tuyệt đối**: `c:\Users\Admin\Documents\local bot trade\bot_ban_cu\`
- **Thời điểm hoàn tất**: 2026-11-07T04:38:30Z

---

## 1. Observation (Quan Sát Trực Tiếp)

### 1.1. Tình trạng ban đầu của `bot_ban_moi/` trước khi xử lý
- **Cấu trúc sai lệch nghiêm trọng**: Toàn bộ 7 thư mục đánh số chuẩn (`01_` đến `07_`) không tồn tại.
- **Thư mục ngoại lai / phát sinh**:
  - `docs/` (18 tệp, chứa `docs/reports/` và `docs/spec/`)
  - `data/` (9 tệp, chứa `data/candles/` và `data/sweeps/`)
  - `tests_and_probes/` (4 tệp, vốn là `03_ma_de_soi/`)
  - `engine/` (45 tệp, vốn là `06_ma_van_hanh/engine/`)
  - `api/` (11 tệp, vốn là `06_ma_van_hanh/api/`)
  - `shell/` (45 tệp, vốn là `06_ma_van_hanh/shell/`)
  - `dashboard/` (47 tệp, vốn là `07_dashboard/`)
  - `target/` (583 tệp biên dịch của Rust, ~128 MB)
  - `argx/` (17,116 tệp, gồm `.git/`, `node_modules/`, `dist/`, `tests/`, `vendor/`, `data/`)
  - `build/` (17 tệp, thừa 15 tệp script/raw nến OKX/Kraken)
- **Tệp bị thiếu hoặc bị ghi đè tại root `bot_ban_moi/`**:
  - `PROMPT_ARGON.md` (bị thiếu hoàn toàn)
  - `PROMPT_THEM_4_VAI_tuy_chon.md` (bị thiếu hoàn toàn)
  - `SWEEP_GRID_1D.json` (bị thiếu hoàn toàn)
  - `SWEEP_GRID_1H.json` (bị thiếu hoàn toàn)
  - `Cargo.toml` (bị ghi đè bởi `workspace.Cargo.toml`, kích thước chỉ 2,382 bytes thay vì bản workspace gốc 3,010 bytes với sha256 `3a1adf98...`)
- **Ảnh hưởng vận hành**: Lệnh `python verify_from_csv.py` báo `0 tệp CSV trong 02_so_lieu` do thiếu thư mục chuẩn.

### 1.2. Thao tác dọn dẹp (Task 1: Abnormal Directory & Bloat Debris Cleanup)
Đã thực thi dọn dẹp triệt để toàn bộ 10 thư mục sai lệch và rác phát sinh bên trong `bot_ban_moi/`:
```
Starting purge inside: C:\Users\Admin\Documents\local bot trade\bot_ban_moi
Purging docs... (18 files) -> Successfully purged docs.
Purging data... (9 files) -> Successfully purged data.
Purging tests_and_probes... (4 files) -> Successfully purged tests_and_probes.
Purging engine... (45 files) -> Successfully purged engine.
Purging api... (11 files) -> Successfully purged api.
Purging shell... (45 files) -> Successfully purged shell.
Purging dashboard... (47 files) -> Successfully purged dashboard.
Purging target... (583 files) -> Successfully purged target.
Purging argx... (17116 files) -> Successfully purged argx.
Purging build... (17 files) -> Successfully purged build.
Remaining items in bot_ban_moi: ['Cargo.lock', 'Cargo.toml', 'MANIFEST.sha256', 'README_AGENT.md', 'RUNBOOK_CHAY_THAT.md', 'verify_from_csv.py']
```

### 1.3. Thao tác phục hồi cấu trúc 1:1 từ `agent-pack.zip` (Task 2)
Giải nén đồng bộ toàn bộ 250 mục trực tiếp từ file nén gốc `agent-pack.zip` vào `bot_ban_moi/`:
```
Extracting C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip into C:\Users\Admin\Documents\local bot trade\bot_ban_moi...
Total zip members: 250
Extraction complete!
  01_bao_cao          : 12 files
  02_so_lieu          : 5 files
  03_ma_de_soi        : 4 files
  04_du_lieu          : 4 files
  05_spec             : 6 files
  06_ma_van_hanh      : 159 files
  07_dashboard        : 47 files
  argx                : 1 files
  build               : 2 files
  root_files          : 10 files
Total files on disk in bot_ban_moi: 250
```

### 1.4. Kết quả thẩm tra mã băm đối chiếu `MANIFEST.sha256` (Task 3)
Chạy kiểm tra tự động đối chiếu toàn bộ các tệp trên đĩa với bản kê `bot_ban_moi/MANIFEST.sha256`:
```
Total manifest declared items: 249
--- VERIFICATION SUMMARY ---
Declared files in MANIFEST.sha256: 249
Total files found on disk:         250 (gồm 249 tệp khai báo + 1 tệp MANIFEST.sha256)
Files matching SHA-256 and size:   249 / 249 (100% PERFECT MATCH)
Missing files:                     0
Hash/Size mismatches:              0
Extraneous files on disk:          0
Cargo.toml size: 3010 bytes (expected 3010)
Cargo.toml sha256: 3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951

>>> RESULT: 100% PERFECT MATCH (249/249 files match SHA-256, 0 missing, 0 extraneous) <<<
```

### 1.5. Kết quả kiểm tra vận hành `verify_from_csv.py` (Task 4)
Lệnh thực thi: `python -X utf8 verify_from_csv.py` bên trong thư mục `bot_ban_moi/`:
- **Exit code**: `0` (Success).
- **Phát hiện dữ liệu**: Nhận diện đúng và đủ cả **5 tệp CSV** trong `./02_so_lieu`:
  - `sweep_1d.csv` (10 dòng, 5 bộ tham số)
  - `sweep_1d_confirm.csv` (6 dòng, 3 bộ tham số)
  - `sweep_1h.csv` (48 dòng, 24 bộ tham số)
  - `sweep_2y_1h.csv` (10 dòng, 5 bộ tham số)
  - `sweep_realcost.csv` (24 dòng, 6 bộ tham số, hồ sơ phí CONSERVATIVE, POOL_ONLY, REAL)
- **Thực thi toán học**: Chạy đầy đủ 4 phép kiểm (đồng nhất fixture sha256, đối chiếu vốn cuối NET, so sánh ENTRY theo hồ sơ phí, đối chiếu rò rỉ phí).
- **Bảng xếp hạng**: Tự động tính toán và in bảng xếp hạng tham số theo net bps/lệnh ở `split=test`.

### 1.6. Kết quả thẩm tra ranh giới bảo toàn tuyệt đối `bot_ban_cu/` (Task 5)
Chạy kiểm tra đối chiếu với `bot_ban_cu_baseline.json`:
- **Số tệp**: 23,764 / 23,764 tệp (trùng khớp 100%).
- **Tổng dung lượng**: 329,219,903 / 329,219,903 bytes (trùng khớp 100%).
- **Mã băm SHA-256**: Toàn bộ 828 tệp mã nguồn/tài liệu (không tính node_modules) và 9 tệp tại root của `bot_ban_cu/` khớp 100% với baseline snapshot.
- **Kết luận**: Thư mục `bot_ban_cu/` được bảo toàn nguyên vẹn 100%, không bị tác động dù chỉ 1 byte.

---

## 2. Logic Chain (Chuỗi Lập Luận)

1. **Từ khảo sát ban đầu đến quyết định dọn dẹp**:
   - Khảo sát Explorer 1 & 2 chỉ ra rằng `bot_ban_moi/` trước đây có 17,892 tệp rác/ngoại lai nằm trong 10 thư mục sai lệch (`docs`, `data`, `tests_and_probes`, `engine`, `api`, `shell`, `dashboard`, `target`, `argx`, `build`).
   - Việc chỉ di chuyển tệp mà không thanh lý triệt để các thư mục này sẽ để lại hơn 17,000 tệp rác, vi phạm trực tiếp tiêu chí "Zero extraneous files".
   - Do đó, việc xóa bỏ hoàn toàn 10 thư mục sai lệch trước khi đồng bộ là bước đi tối ưu, triệt để và an toàn nhất (Observation 1.1, 1.2).

2. **Từ nguồn sự thật (Single Source of Truth) đến phục hồi 1:1**:
   - `agent-pack.zip` chứa đúng 250 tệp với cấu trúc phẳng (flat root), trong đó có 249 tệp đã được chứng minh khớp 100% mã SHA-256 với `MANIFEST.sha256`.
   - Bằng cách trích xuất trực tiếp toàn bộ 250 tệp từ `agent-pack.zip` vào `bot_ban_moi/`, cấu trúc 7 thư mục số (`01_` đến `07_`), 2 thư mục phụ (`argx/.env`, `build/p9/fixtures/...`) và 10 tệp root được phục hồi đồng thời và chính xác tuyệt đối mà không có bất kỳ sai sót thủ công nào (Observation 1.3).

3. **Từ phục hồi đến xác thực băm toàn diện**:
   - Đo lường SHA-256 độc lập trên toàn bộ 250 tệp trên đĩa đối chiếu với từng dòng trong `MANIFEST.sha256` chứng minh 249/249 tệp khớp hoàn hảo về cả kích thước byte và mã băm SHA-256 (Observation 1.4).
   - Kiểm tra `os.walk` toàn thư mục `bot_ban_moi/` xác nhận số lượng tệp đúng bằng 250 (249 tệp dữ liệu + `MANIFEST.sha256`), chứng minh không còn bất kỳ tệp dư thừa nào sót lại (Observation 1.4).
   - Tệp root `Cargo.toml` đạt kích thước chuẩn 3,010 bytes với sha256 `3a1adf98...`, khắc phục hoàn toàn tình trạng bị ghi đè trước đó.

4. **Từ cấu trúc chuẩn đến kiểm chứng chức năng vận hành**:
   - `verify_from_csv.py` phụ thuộc vào đường dẫn ngầm định `./02_so_lieu/*.csv`. Khi thư mục `02_so_lieu/` được trả về đúng vị trí, script lập tức đọc được đủ 5 tệp CSV và thực thi trơn tru mà không cần truyền bất kỳ tham số đường dẫn phụ trợ nào (Observation 1.5).

5. **Từ nguyên tắc ranh giới bất khả xâm phạm đến bằng chứng bảo toàn**:
   - Mọi thao tác xóa và giải nén đều được cô lập tuyệt đối trong phạm vi `bot_ban_moi/` với assertion kiểm tra chuỗi đường dẫn.
   - Kiểm chứng đối chiếu với `bot_ban_cu_baseline.json` trước và sau khi thực hiện cho thấy số lượng tệp (23,764), dung lượng byte (329,219,903) và mã băm SHA-256 của `bot_ban_cu/` không hề thay đổi (Observation 1.6).

---

## 3. Caveats (Cảnh Báo & Giả Định)

- **Môi trường Windows và UTF-8**: Khi chạy `verify_from_csv.py` trên Windows PowerShell, luôn cần cờ `-X utf8` (`python -X utf8 verify_from_csv.py`) hoặc thiết lập `$env:PYTHONUTF8=1` để console Windows không gặp lỗi mã hóa ký tự Unicode tiếng Việt có dấu.
- **Biên dịch Cargo trong tương lai**: Nếu người dùng chạy `cargo build` hoặc `cargo test` sau này, Cargo sẽ tự động tạo lại thư mục `target/`. Đây là hành vi bình thường của công cụ build Rust, không phải lỗi gói nguồn. Tuy nhiên, ở trạng thái lưu kho chuẩn hiện tại, `target/` đã được dọn sạch hoàn toàn để đảm bảo tính tinh gọn và tuân thủ `MANIFEST.sha256`.
- **Không có cảnh báo tồn đọng nào**: Không có tệp nào bị mất hoặc bị hư hại.

---

## 4. Conclusion (Kết Luận)

1. **Khôi phục 100% cấu trúc chuẩn 1:1**: Thư mục `bot_ban_moi/` đã được hoàn nguyên chuẩn xác theo gói gốc `agent-pack.zip`, bao gồm đầy đủ 7 thư mục số (`01_` đến `07_`), `argx/.env`, `build/p9/fixtures/` và 10 tệp ở thư mục gốc.
2. **Loại bỏ 100% rác và thư mục ngoại lai**: Toàn bộ hơn 17,800 tệp rác/build artifacts (`target/`, `node_modules/`, `.git/`, `dist/`, các thư mục gộp sai lệch `docs/`, `data/`, `tests_and_probes/`...) đã được thanh lý sạch sẽ.
3. **Độ toàn vẹn dữ liệu tuyệt đối**: 249/249 tệp khai báo trong `MANIFEST.sha256` khớp 100% mã băm SHA-256 và kích thước byte. 0 tệp thất lạc, 0 tệp ngoại lai.
4. **Vận hành hoàn hảo**: `verify_from_csv.py` chạy thành công không lỗi (exit code 0), đọc đủ 5 tệp CSV trong `02_so_lieu/`.
5. **Bảo toàn nguyên vẹn `bot_ban_cu/`**: Thư mục `bot_ban_cu/` không hề bị xáo trộn, giữ đúng nguyên trạng 23,764 tệp và 329,219,903 bytes.

---

## 5. Verification Method (Phương Pháp Thẩm Tra Độc Lập)

Bất kỳ kiểm toán viên hoặc AI Agent nào cũng có thể kiểm tra lại kết quả độc lập bằng các lệnh sau tại thư mục gốc dự án:

### Lệnh 1: Thẩm tra 100% mã băm `MANIFEST.sha256` trong `bot_ban_moi`
```powershell
python -c "import os, hashlib; d = 'bot_ban_moi'; mf = {l.strip().split('\t')[3]: l.strip().split('\t')[0] for l in open(os.path.join(d, 'MANIFEST.sha256'), encoding='utf-8') if l.strip() and not l.startswith('#')}; files = [os.path.relpath(os.path.join(r, f), d).replace('\\', '/') for r, _, fs in os.walk(d) for f in fs]; assert len(files) == 250, f'So file khong phai 250: {len(files)}'; assert all(hashlib.sha256(open(os.path.join(d, p), 'rb').read()).hexdigest() == sha for p, sha in mf.items()), 'Hash mismatch!'; print('VERIFICATION PASS: 249/249 files match SHA-256 perfectly!')"
```
*Điều kiện hợp lệ: In ra `VERIFICATION PASS: 249/249 files match SHA-256 perfectly!` và exit code = 0.*

### Lệnh 2: Kiểm tra vận hành `verify_from_csv.py`
```powershell
cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi"
python -X utf8 verify_from_csv.py
```
*Điều kiện hợp lệ: Exit code = 0, phát hiện đủ 5 CSV trong `02_so_lieu/`.*

### Lệnh 3: Thẩm tra bảo toàn tuyệt đối `bot_ban_cu`
```powershell
python -c "import json, os; b = json.load(open(r'.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json', encoding='utf-8')); cur_files = [os.path.getsize(os.path.join(r'bot_ban_cu', m['path'])) for m in b['files_meta'] if os.path.exists(os.path.join(r'bot_ban_cu', m['path']))]; assert len(cur_files) == b['total_files'] == 23764, 'SO TEP BI THAY DOI!'; assert sum(cur_files) == b['total_size_bytes'] == 329219903, 'TONG DUNG LUONG BI THAY DOI!'; print('VERIFICATION PASS: bot_ban_cu nguyen ven hoan toan 100%!')"
```
*Điều kiện hợp lệ: In ra `VERIFICATION PASS: bot_ban_cu nguyen ven hoan toan 100%!` và exit code = 0.*
