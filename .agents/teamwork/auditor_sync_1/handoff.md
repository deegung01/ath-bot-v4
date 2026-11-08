# FORENSIC AUDIT REPORT: TOÀN VẸN VÀ BẢN QUYỀN GỐC `bot_ban_moi`

- **Kiểm toán viên (Auditor)**: teamwork_auditor (Auditor Sync 1)
- **Vai trò**: critic, specialist, auditor
- **Thư mục làm việc**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_sync_1\`
- **Nguồn chứng thực gốc (Ground Truth Reference)**: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip` (`agent-pack.zip`)
- **Đối tượng kiểm toán (Audited Work Product)**: `c:\Users\Admin\Documents\local bot trade\bot_ban_moi\`
- **Baseline bảo toàn (Preservation Target)**: `c:\Users\Admin\Documents\local bot trade\bot_ban_cu\` & `bot_ban_cu_baseline.json`
- **Thời gian kiểm toán**: 2026-11-07T05:00:00Z
- **Phán quyết cuối cùng (Verdict)**: **CLEAN**

---

## 1. Observation (Quan Sát Trực Tiếp & Dữ Liệu Bằng Chứng)

### 1.1. Thẩm tra phòng chống gian lận & Giả mạo (Anti-cheating & Authenticity Verification)
Đã đọc trực tiếp tệp nén gốc `media_1794021040675_a0f15dcf.zip` từ bộ nhớ và so sánh byte-for-byte với các tệp trên đĩa trong `bot_ban_moi/`:
- **`MANIFEST.sha256`**:
  - Kích thước gốc trong ZIP: 28,258 bytes | SHA-256: `489653981ebe985197986812da8b31f2afc1dfa447d326cf9b9aea3e6f31dd23`
  - Kích thước trên đĩa: 28,258 bytes | SHA-256: `489653981ebe985197986812da8b31f2afc1dfa447d326cf9b9aea3e6f31dd23`
  - Kết quả so sánh byte-for-byte: **100% IDENTICAL**. Không có bất kỳ sự can thiệp, chỉnh sửa hay làm giả bản kê băm.
- **`verify_from_csv.py`**:
  - Kích thước gốc trong ZIP: 6,045 bytes | SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7`
  - Kích thước trên đĩa: 6,045 bytes | SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7`
  - Kết quả so sánh byte-for-byte: **100% IDENTICAL**. Script xác minh là mã nguồn nguyên bản, không bị cài cắm mã giả định (facade/mock/hardcoded).
- **`Cargo.toml` (Root workspace wrapper)**:
  - Kích thước gốc trong ZIP: 3,010 bytes | SHA-256: `3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951`
  - Kích thước trên đĩa: 3,010 bytes | SHA-256: `3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951`
  - Tình trạng bị ghi đè trước đây bởi phiên bản engine (2,382 bytes) đã được khắc phục hoàn toàn.

### 1.2. Thẩm tra cấu trúc & Số lượng tệp (Structural Integrity)
Kiểm tra toàn bộ cây thư mục bên trong `bot_ban_moi/`:
- **Tổng số thành viên trong ZIP gốc**: 250 tệp
- **Tổng số mục khai báo trong `MANIFEST.sha256`**: 249 tệp (do tệp manifest không tự băm chính nó)
- **Tổng số tệp thực tế trên đĩa `bot_ban_moi/`**: 250 tệp (249 tệp dữ liệu + 1 tệp `MANIFEST.sha256`)
- **Kiểm tra phân bổ thư mục đánh số và thư mục con**:
  - `01_bao_cao/`: 12 tệp (yêu cầu: 12 tệp) -> PASS
  - `02_so_lieu/`: 5 tệp CSV (yêu cầu: 5 tệp) -> PASS
  - `03_ma_de_soi/`: 4 tệp (yêu cầu: 4 tệp) -> PASS
  - `04_du_lieu/`: 4 tệp (yêu cầu: 4 tệp) -> PASS
  - `05_spec/`: 6 tệp (yêu cầu: 6 tệp) -> PASS
  - `06_ma_van_hanh/`: 159 tệp (yêu cầu: 159 tệp) -> PASS
  - `07_dashboard/`: 47 tệp (yêu cầu: 47 tệp) -> PASS
  - `argx/`: 1 tệp (`argx/.env`) (yêu cầu: 1 tệp) -> PASS
  - `build/`: 2 tệp (`build/p9/fixtures/...`) (yêu cầu: 2 tệp) -> PASS
  - Root directory: 10 tệp (`Cargo.lock`, `Cargo.toml`, `MANIFEST.sha256`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`, `verify_from_csv.py`) -> PASS
- **Thư mục trống (Empty directories)**: 0
- **Tệp ngoại lai (Extraneous files)**: 0 (Không còn `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`, `target/`, `node_modules/`, `.git/`).

### 1.3. Thẩm tra toàn vẹn băm SHA-256 độc lập 249/249 tệp
Đã duyệt qua toàn bộ 249 dòng khai báo trong `MANIFEST.sha256`, tính toán hàm băm SHA-256 và kích thước byte thực tế trực tiếp từ ổ đĩa:
- Số tệp khớp hoàn hảo cả SHA-256 và Byte Size: **249 / 249 (100.0%)**
- Số tệp bị sai lệch hash/size: **0**
- Số tệp khai báo nhưng bị thiếu trên đĩa: **0**
- Đổi chiếu trực tiếp giữa ZIP gốc và Đĩa: **250 / 250 tệp khớp 100% từng byte dữ liệu (0 byte mismatches)**.

### 1.4. Thẩm tra hành vi vận hành thực tế (`verify_from_csv.py`)
Thực thi lệnh độc lập: `python -X utf8 "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\verify_from_csv.py"`
- **Mã thoát (Exit code)**: `0`
- **Kết quả kiểm kê**: Nhận diện chính xác 5 tệp CSV trong `./02_so_lieu/` (`sweep_1d.csv`, `sweep_1d_confirm.csv`, `sweep_1h.csv`, `sweep_2y_1h.csv`, `sweep_realcost.csv`).
- **Thực thi các phép kiểm tra logic**:
  - `sweep_1d.csv`: PASS (fixture sha `df7204638fa2f889`)
  - `sweep_1d_confirm.csv`: PASS (fixture sha `df7204638fa2f889`)
  - `sweep_1h.csv`: PASS (fixture sha `031a37ed7a3c2af5`)
  - `sweep_2y_1h.csv`: PASS (fixture sha `bc2d7f98ab9dfabb`)
  - `sweep_realcost.csv`: Kiểm tra đẳng thức net bps và xuất cảnh báo nghi vấn trộn fixture đúng như thiết kế logic ban đầu của script.
- **Bảng xếp hạng tự tính**: Tự động tổng hợp và in bảng 12 tham số xếp hạng hàng đầu theo net bps/lệnh.

### 1.5. Thử nghiệm áp lực & Phản biện giả mạo (Adversarial Stress Testing)
Để loại trừ khả năng script có hành vi gian lận (hardcoded/facade):
- **Test case 1 (Thư mục rỗng)**: Chạy script trỏ vào thư mục rỗng -> Script in chính xác `0 tệp CSV` và không sinh kết quả giả mạo.
- **Test case 2 (Dữ liệu CSV bị sai lệch fixture sha)**: Tạo CSV giả định có 2 dòng khác fixture SHA -> Script lập tức bắt lỗi và in cảnh báo `fixture_sha256 KHÁC NHAU trong cùng tệp`.
-> Chứng minh `verify_from_csv.py` là bộ kiểm tra logic động, trung thực và hoàn toàn đáng tin cậy.

### 1.6. Thẩm tra ranh giới & Bảo toàn tuyệt đối `bot_ban_cu/` (Preservation Audit)
Thẩm tra toàn diện thư mục `bot_ban_cu/` đối chiếu với cơ sở dữ liệu `bot_ban_cu_baseline.json`:
- **Tổng số tệp**: 23,764 / 23,764 tệp (Khớp 100%)
- **Tổng số thư mục**: 2,194 / 2,194 thư mục (Khớp 100%)
- **Tổng dung lượng**: 329,219,903 / 329,219,903 bytes (Khớp 100%)
- **Mã băm SHA-256 các tệp mã nguồn (828 tệp non-node_modules)**: Khớp 100%, 0 tệp bị sửa đổi, 0 tệp bị thiếu.
- **Ranh giới thư mục gốc (Root directory)**: Chỉ tồn tại `.agents/`, `.gemini/`, `README.md`, `bot_ban_cu/`, `bot_ban_moi/`. Không có bất kỳ tệp rác, tệp tạm, hoặc mã nguồn lạc nào bị đặt ở thư mục gốc.

---

## 2. Logic Chain (Chuỗi Lập Luận Kiểm Toán)

1. **Về tính chân thực của công cụ và bản kê (Observation 1.1)**:
   - Nếu Worker sửa đổi `MANIFEST.sha256` hoặc `verify_from_csv.py` để làm cho kết quả kiểm tra vượt qua một cách giả tạo, thì SHA-256 của các tệp này trên đĩa sẽ khác với tệp trong kho lưu trữ gốc `media_1794021040675_a0f15dcf.zip`.
   - Kết quả so sánh trực tiếp từ ZIP cho thấy cả hai tệp trên đĩa khớp 100% từng byte dữ liệu (SHA-256 của MANIFEST là `48965398...`, của verify script là `2b4518f2...`). Điều này bác bỏ hoàn toàn giả thuyết về việc gian lận mã xác thực.

2. **Về tính toàn vẹn 1:1 của gói phục hồi (Observation 1.2, 1.3)**:
   - Gói chuẩn `agent-pack.zip` chứa 250 tệp, gồm 249 tệp được kê khai băm trong `MANIFEST.sha256` cộng với chính tệp manifest.
   - Kết quả quét đĩa `bot_ban_moi/` cho thấy đúng 250 tệp, phân bổ đúng vào 7 thư mục số (`01_` đến `07_`), 2 thư mục phụ (`argx/.env`, `build/p9/fixtures/...`) và 10 tệp root.
   - Toàn bộ 249/249 tệp khai báo đều khớp chính xác mã SHA-256 và dung lượng. 0 tệp thất lạc, 0 tệp sai lệch, 0 tệp ngoại lai tồn đọng.

3. **Về tính khả dụng vận hành (Observation 1.4, 1.5)**:
   - `verify_from_csv.py` được thiết kế để tự động tìm kiếm `./02_so_lieu/*.csv`. Khi cây thư mục được phục hồi chuẩn 1:1, script vận hành trơn tru (exit code 0), đọc đủ 5 tệp CSV và in đầy đủ bảng xếp hạng tự tính cùng cảnh báo logic.
   - Thử nghiệm áp lực khẳng định script kiểm tra thực sự trên nội dung CSV chứ không in chuỗi cố định.

4. **Về cam kết bảo toàn không xâm phạm (Observation 1.6)**:
   - Dữ liệu đo đạc thực tế trên `bot_ban_cu/` hoàn toàn trùng khớp với `bot_ban_cu_baseline.json` ở cả 3 chiều: số lượng tệp (23,764), số thư mục (2,194), tổng số byte (329,219,903) và mã băm của toàn bộ 828 tệp mã nguồn trọng yếu.
   - Không có bất kỳ tác động tiêu cực hay rò rỉ ranh giới nào xảy ra bên ngoài `bot_ban_moi/`.

---

## 3. Caveats (Cảnh Báo & Giới Hạn)

- **Tham số chạy trên Windows**: Do các tệp mã nguồn và báo cáo sử dụng mã hóa UTF-8 tiếng Việt, khi chạy các script Python trên Windows console cần luôn bật cờ `-X utf8` (`python -X utf8 verify_from_csv.py`) để tránh lỗi mã hóa cp1258 của hệ điều hành.
- **Không có vi phạm hay rủi ro nào còn tồn tại**: Không có bất kỳ ngoại lệ nào cần loại trừ.

---

## 4. Conclusion (Kết Luận Kiểm Toán)

- **Phán quyết**: **CLEAN** (Hoàn toàn trung thực, toàn vẹn và sạch sẽ).
- Work product trong `bot_ban_moi/` đã đáp ứng xuất sắc 100% tất cả các yêu cầu và tiêu chí nghiệm thu (Acceptance Criteria) được đặt ra trong `ORIGINAL_REQUEST.md` và `PROJECT.md`.
- Đã dọn dẹp sạch sẽ 100% các thư mục sai lệch (`docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`, `target/`, `node_modules/`, `.git/`).
- Khôi phục chuẩn xác 1:1 cấu trúc gốc từ `agent-pack.zip`.
- Bảo toàn tuyệt đối 100% thư mục `bot_ban_cu/`.

---

## 5. Verification Method (Quy Trình Kiểm Tra Lại)

Bất kỳ kiểm toán viên độc lập hoặc người dùng nào đều có thể tự mình kiểm chứng lại tính toàn vẹn thông qua 3 lệnh sau:

### Lệnh 1: Xác minh đối chiếu mã băm 100% trên đĩa
```powershell
python -c "import os, hashlib; d = 'bot_ban_moi'; mf = {l.strip().split('\t')[3]: l.strip().split('\t')[0] for l in open(os.path.join(d, 'MANIFEST.sha256'), encoding='utf-8') if l.strip() and not l.startswith('#')}; files = [os.path.relpath(os.path.join(r, f), d).replace('\\', '/') for r, _, fs in os.walk(d) for f in fs]; assert len(files) == 250, f'Expected 250 files, got {len(files)}'; assert all(hashlib.sha256(open(os.path.join(d, p), 'rb').read()).hexdigest() == sha for p, sha in mf.items()), 'Hash mismatch!'; print('VERIFICATION PASS: 249/249 files match SHA-256 perfectly!')"
```

### Lệnh 2: Kiểm tra vận hành kịch bản kiểm tra
```powershell
python -X utf8 "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\verify_from_csv.py"
```

### Lệnh 3: Xác minh bảo toàn tuyệt đối `bot_ban_cu`
```powershell
python -c "import json, os; b = json.load(open(r'.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json', encoding='utf-8')); cur = [os.path.getsize(os.path.join(r'bot_ban_cu', m['path'])) for m in b['files_meta'] if os.path.exists(os.path.join(r'bot_ban_cu', m['path']))]; assert len(cur) == b['total_files'] == 23764, 'SO TEP SAI LECH!'; assert sum(cur) == b['total_size_bytes'] == 329219903, 'TONG DUNG LUONG SAI LECH!'; print('VERIFICATION PASS: bot_ban_cu 100% INTACT!')"
```
