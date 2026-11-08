# RUNBOOK — CHẠY THẬT trong sandbox (Rust + Python). Đọc trước khi chạy bất cứ lệnh nào

Gói này **tự đủ để biên dịch và chạy lại** harness backtest. Bạn (model) hãy **tự chạy** thay vì tin bảng số có sẵn:
mọi kết luận trong `01_bao_cao/` phải **tái lập được** từ `04_du_lieu/` + mã trong `03_ma_de_soi/` + `06_ma_van_hanh/`.

> ⚠️ Harness **KHÔNG ký, KHÔNG phát, KHÔNG gọi mạng**: nến đọc từ đĩa, quote/ví/đồng hồ là bản giả tất định, pipeline ở
> `MODE=PAPER` và có `assert_eq!(res.broadcasts, 0)` ở MỌI intent. Chạy nó không thể tiêu tiền.

> **Lần chạy ĐẦU tiên mất vài phút để biên dịch** (crate `alloy` rất nặng): hãy chạy
> `cargo build --tests -p engine` một lần trước, hoặc đặt timeout ≥ 10 phút cho lệnh `cargo test` đầu tiên.
> Các lần sau chỉ ~1–2 s biên dịch + thời gian chạy thật ở bảng dưới.
> **Trong gói có đủ 4 bộ nến**: `build/p9/fixtures/candles_year_1d.json` (mặc định của harness, 799 nến 1D) ·
> `04_du_lieu/candles_year_1h.json` (8.760 nến 1H) · `04_du_lieu/candles_2years_1h.json` (17.520 nến 1H) ·
> `build/p9/fixtures/candles_p9_5.json` (899 nến 1m, ghim của phase P9-5) ⇒ **mọi test trong `engine/tests/` đều chạy được**.

## 0. Chuẩn bị (1 lần)

```bash
rustup --version || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
export PATH="$HOME/.cargo/bin:$PATH"
cargo --version          # cần >= 1.75
python3 --version        # để chạy verify_from_csv.py
```
Harness đọc **cấu hình** từ `ath_bot/.env` (hoặc fallback `argx/.env`) ⇒ trong gói
**đã có `ath_bot/.env` bản đã lọc** (`MODE=PAPER`, `PRIVATE_KEY=` rỗng, `DASHBOARD_AUTH_TOKEN=` rỗng). **KHÔNG sửa nó**
muốn thử tham số thì dùng biến môi trường `ATH_BT_*` (hoặc `ARGX_BT_*`, mục 2).

## 1. Kiểm nhanh (30 giây) — PHẢI làm đầu tiên

```bash
python3 verify_from_csv.py                      # đọc 02_so_lieu/*.csv: phép kiểm nội tại + bảng xếp hạng tự tính
python3 - <<'PY'
import hashlib, json, pathlib
for p in sorted(pathlib.Path('04_du_lieu').glob('*.json')):
    b = p.read_bytes(); d = json.loads(b)
    c = d['candles'] if isinstance(d, dict) else d
    print(f"{p.name:26s} {len(c):6d} nến · sha256={hashlib.sha256(b).hexdigest()[:16]}… · meta.sha ghim? "
          f"{d.get('meta',{}).get('count') if isinstance(d,dict) else '-'}")
PY
```

## 2. Bảng lệnh — có THỜI GIAN THẬT (đo trên máy 4 GB; sandbox nhanh hơn)

| Việc | Lệnh | Thời gian |
|---|---|---|
| **Smoke 1D (nhanh nhất)** | `cargo test --test backtest_year_1d -- --nocapture` | biên dịch ~20-40 s + chạy **~11 s** |
| 1D, chỉ 1 kịch bản vốn | `ARGX_BT_SCENARIOS=25 cargo test --test backtest_year_1d -- --nocapture` | ~5 s |
| **1 năm 1H, 1 kịch bản** | `ARGX_BT_FIXTURE=$PWD/04_du_lieu/candles_year_1h.json ARGX_BT_EXPECT_SHA256=031a37ed7a3c2af53a6976b46cfdc763ec08ab6466c5ed7fce65cec859aedfc3 ARGX_BT_SCENARIOS=25 ARGX_BT_REPORT=/tmp/bt_1h.md cargo test --test backtest_year_1d -- --nocapture` | **~5 phút** |
| 1 năm 1H, đủ 6 kịch bản (mặc định) | như trên nhưng **bỏ** `ARGX_BT_SCENARIOS` | **~28 phút** ⚠️ có thể vượt hạn mức sandbox |
| 2 năm 1H (17.520 nến), 1 kịch bản | `ARGX_BT_FIXTURE=$PWD/04_du_lieu/candles_2years_1h.json ARGX_BT_EXPECT_SHA256=bc2d7f98ab9dfabb4e3949c4a33847b05bd381ce2186ab969e1a152cc26f4762 ARGX_BT_SCENARIOS=25 ARGX_BT_REPORT=/tmp/bt_2y.md cargo test --test backtest_year_1d -- --nocapture` | **~9 phút** |
| **Quét tham số nhỏ (2 bộ, 1D)** | xem mục 3 | **~1 phút** |
| Quét 2 bộ trên 1 năm 1H | mục 3, fixture 1H | ~9 phút |
| Quét 1 bộ trên 2 năm 1H | mục 3, fixture 2 năm | ~18 phút |

**Mẹo chống timeout:** luôn đặt `ARGX_BT_REPORT=/tmp/...` và `ARGX_BT_CSV=/tmp/...` (đường dẫn tuyệt đối được giữ nguyên;
đường dẫn tương đối bị "nẹp" vào gốc gói), và **chạy 1 kịch bản vốn** trước khi chạy đủ.

## 3. Quét tham số (cơ chế ghi đè — thứ đáng kiểm nhất)

Tạo JSON danh sách bộ (tên khoá = **đúng tên biến trong `.env`**):

```bash
cat > /tmp/sweep.json <<'JSON'
[ {"label":"BASE","STOP_MAX_BPS":""},
  {"label":"STOP400","STOP_MAX_BPS":"400"},
  {"label":"H72_SP200","STOP_MAX_BPS":"400","MAX_HOLD_HOURS":"72","MIN_SPACING_BPS":"200"} ]
JSON
ARGX_BT_SWEEP=/tmp/sweep.json ARGX_BT_CSV=/tmp/sweep_myrun.csv \
ARGX_BT_COST_PROFILE=REAL \
cargo test --test backtest_year_1d -- --nocapture       # fixture mặc định = 1D (nhanh)
cat /tmp/sweep_myrun.csv | head -8
```

- `ARGX_BT_OVERRIDES` = ghi đè CƠ SỞ cho **mọi** bộ của lượt (dạng `KEY=VALUE,KEY=VALUE`).
- `ARGX_BT_TEETH_LABELS` = tên 2 bộ dùng cho **phép kiểm "có răng"**: harness assert 2 bộ đó PHẢI khác nhau trên
  ≥1 cột metrics; nếu bạn thấy nó PASS thì cơ chế ghi đè CÓ ĂN.
- `ARGX_BT_COST_PROFILE` ∈ `CONSERVATIVE` (mặc định, 20,79 bps/vòng) · `REAL` (~13,6) · `POOL_ONLY` (~10,03).
- `ARGX_BT_COST_MULT=N` = nhân chi phí trừ-tại-fill ×N (dùng để chứng minh cột NET đổi theo chi phí).
- `ARGX_BT_TREND_FILTER=sma200` = proxy "bỏ ENTRY khi close < SMA200" (KHÔNG phải hành vi engine).

## 4. Bốn PHÉP KIỂM bạn nên tự chạy (và báo cáo lại)

1. **Tái lập**: chạy mục 2 dòng 1 (mặc định 1D) rồi so bảng §2 của `01_bao_cao/backtest_year_1d.md` với
   `/tmp/backtest_year_1d.md` vừa sinh. **Khác nhau một số ⇒ báo cáo gửi kèm là SAI/CŨ** (phát hiện loại CHẶN).
   (Mẹo: `diff <(grep -E '^\|' /tmp/backtest_year_1d.md) <(grep -E '^\|' build/p9/backtest_year_1d.md)` — đường dẫn gốc trong gói.)
2. **Răng của cơ chế ghi đè**: chạy quét ở mục 3 với `STOP_MAX_BPS=1` vs `800` ⇒ **số lệnh/net PHẢI khác**. Giống nhau ⇒ BUG.
3. **Chi phí**: chạy cùng 1 bộ với `ARGX_BT_COST_PROFILE=CONSERVATIVE` rồi `=POOL_ONLY` ⇒ xác nhận chênh lệch
   ≈ 10 bps/lệnh (biên `EXIT_COST_MARGIN_BPS`). Nếu chênh khác nhiều ⇒ nghi vấn kế toán.
4. **Bịp số**: tìm `01_bao_cao/` xem có câu nào khẳng định "lãi/hoà" mà CSV không đỡ được. Ví dụ có thật trong gói:
   1 năm 1H test **+42,29 bps/lệnh** nhưng 2 năm cùng bộ chỉ **+6,82** ⇒ phải kiểm câu kết luận có dùng đúng dữ liệu hay không.

## 5. Trả về cái gì

Dán: (a) output `verify_from_csv.py`; (b) **output cargo THẬT** của ≥1 lượt bạn tự chạy (kèm `test result: ok. …`);
(c) kết quả 4 phép kiểm ở mục 4 (PASS/FAIL + số); (d) mọi phát hiện kèm bằng chứng; (e) **điều bạn KHÔNG kiểm được**.
Không có output cargo thật ⇒ mọi khẳng định về số liệu phải ghi **UNVERIFIED**.
