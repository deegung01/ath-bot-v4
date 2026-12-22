//! §108 — **phân loại mã lý do**, và phép **QUÉT NGUỒN** tự bắt mã mới chưa phân loại.
//!
//! Vì sao phải TƯỜNG MINH: bản TS đã trả giá cho lỗ *"mã rơi vào vùng mơ hồ = hệ thống bỏ cuộc im lặng"*
//! (`build/p7/BRIEF_TEMPLATE.md` §4; review P7 mục B2: phép quét cũ **mù** với mã do tầng PORT trả về).
//! Ba danh sách, RỜI NHAU:
//!  - [`RETRYABLE_EXIT_CODES`] — danh sách TRẮNG: thử lại có ý nghĩa (trạng thái thị trường/chain tạm thời);
//!  - [`NEVER_RETRY_CODES`] — CẤM retry: *"có thể đã ghi ra chain"* / lỗi cấu trúc tất định / mã chỉ sinh ở
//!    đường ENTRY-TARGET (khai ở đây để **không mã nào** nằm ngoài mọi danh sách);
//!  - [`ALERT_ON_STOP_CODES`] — dừng vì mã này thì **phải RUNG CHUÔNG**; là TẬP CON của `NEVER_RETRY_CODES`.
//!
//! Port NGUYÊN từ `argx/src/executor/exitRetry.ts` (oracle, chỉ đọc). Chỉ thêm ĐÚNG MỘT mã của bản Rust:
//! `STORAGE_ERROR` (xem ghi chú tại chỗ khai) — bản TS để lỗi SQLite ném ra ngoài, bản Rust phải phân loại.

/// Mã lỗi **THOÁNG QUA** — thử lại có ý nghĩa vì chúng phụ thuộc trạng thái thị trường/chain lúc gọi.
/// Danh sách này là danh sách TRẮNG: mã KHÔNG nằm trong đây (kể cả mã chưa biết) KHÔNG được retry.
pub const RETRYABLE_EXIT_CODES: &[&str] = &[
    "FEED_QUOTE_DEVIATION", // Part D dòng 5128 — lý do tồn tại của cả vòng lặp này
    "STALE_QUOTE",          // §49: quote quá tuổi -> re-quote là đúng thuốc
    "QUOTE_ERROR",          // quoter trả lỗi tạm thời / amountOut=0 cho lần gọi này
    "NO_POOL",              // chưa chọn được pool ở lần này (RPC/độ sâu) -> lượt sau có thể có
    "PRICE_IMPACT_TOO_HIGH", // vượt trần NỚI của PROTECTIVE là trạng thái thị trường TẠM THỜI — re-quote
    "ZERO_LIQUIDITY", // R3: liquidity đọc về 0 (chain/RPC hụt) -> re-quote; thanh khoản thật luôn > 0
    "GAS_STARVED", // hết ETH trả phí: ví có thể vừa được nạp; thoát vị thế vẫn là ưu tiên (Part D)
    "GAS_TOO_EXPENSIVE", // (exit dùng `gasReserveOk` nên lệnh thoát không sinh mã này; giữ cho đường khác)
    "SIMULATION_FAILED", // mô phỏng revert vì trạng thái pool/override tạm thời -> re-quote rồi thử lại
    // ─── B2 (P7): mã do tầng PORT trả về ───
    // `pipeline` chuyển tiếp NGUYÊN VĂN `sim.code` vào `reason.code` của lệnh thoát ở bước 17. Trước B2,
    // lớp mã này KHÔNG nằm trong bất kỳ danh sách nào và cũng không bị phép quét nhìn thấy ⇒ lệnh thoát
    // "bỏ cuộc im lặng" (1 lần thử, 0 alert). Mô phỏng cục bộ là eth_call: KHÔNG tiêu gas, nên thử lại là
    // rẻ và đúng cho các mã mang tính trạng thái thị trường/tạm thời; hết lượt vẫn luôn có chuông `critical`.
    "EXECUTION_REVERTED",
    "UNKNOWN_REVERT",
    "SLIPPAGE_TOO_TIGHT", // "Too little received": giá chạy trong lúc gọi -> re-quote (§49)
    "SQUARE_ROOT_PRICE_LIMIT_REACHED",
    "GAS_LIMIT",
    "INSUFFICIENT_NATIVE_FOR_GAS", // ví có thể vừa được nạp ETH trả phí (lệnh thoát vẫn là ưu tiên — Part D)
    "QUOTE_REVERTED",              // `POOL_REJECT` của quoter: eth_call quoter revert -> gọi lại
    // ─── mã CHỈ CÓ Ở BẢN RUST (khác TS có chủ ý — xem `build/p9/notes_P9-2.md` §3.3) ───
    // Ký LỖI (thiết bị/khoá/ví bị khoá): tx **CHƯA** ra chain, nonce/gas chưa bị tiêu ⇒ thử lại là đúng.
    // Bản TS không có mã này vì `pipeline.ts` để `sign()` NÉM ra ngoài ⇒ văng khỏi vòng retry (0 alert,
    // không phân loại) — đúng cái lỗ mà F3 đã sửa ở đường `broadcast`; engine Rust phân loại tường minh.
    "SIGN_ERROR",
    // ─── P9-3 (tầng EVM): đọc ví lỗi = lỗi RPC/TẠM THỜI ⇒ thử lại có nghĩa ───
    // Khác hẳn `NOT_AN_EOA` (tất định: ví CÓ code thì mãi có code). Đây là "chưa ĐỌC được thế giới",
    // không phải "thế giới sai" — và bản TS cũng để lỗi đọc ví ném ra ngoài.
    "WALLET_READ_ERROR",
    // ─── M2 (Arbitrum / Solana hardening) ───
    "TX_EXPIRED",
    "JUPITER_QUOTE_ERROR",
    "SOLANA_RPC_ERROR",
    "JITO_BUNDLE_ERROR",
];

/// Mã lỗi **CẤM retry** — nơi khai TƯỜNG MINH mọi mã mà một lần thử có thể trả về mà KHÔNG được thử lại:
///  (a) *"có thể đã ghi ra chain"* / *"thế giới không nhất quán"* (§89 lớp INTEGRITY) ⇒ dừng ngay VÀ rung chuông;
///  (b) lỗi CẤU TRÚC / TẤT ĐỊNH (cấu hình sai, calldata sai, thiếu trần…) ⇒ dừng là đủ, không ồn;
///  (c) mã chỉ sinh ở đường ENTRY/TARGET — khai ở đây để KHÔNG mã nào nằm ngoài mọi danh sách.
pub const NEVER_RETRY_CODES: &[&str] = &[
    // (a) có thể đã ghi ra chain / thế giới không nhất quán — §109 dòng 3220, §147 dòng 3981, §89
    "UNKNOWN_TX_STATE",
    "PENDING_TX_EXISTS",
    "DUPLICATE_INTENT",
    "BALANCE_MISMATCH",
    "CIRCUIT_BREAKER_INTEGRITY",
    // F3 (P7 — §147 dòng 3986-3988): `broadcast` NÉM lỗi (RPC timeout SAU khi đã gửi) ⇒ "tx CÓ THỂ đã ra
    // chain" — pipeline coi như ĐÃ GHI, giữ nonce trong làn. Thử lại = phát một tx MỚI trên cùng nonce ⇒ có
    // thể tạo HAI tx hợp lệ cho một lệnh. Lớp `wrote` (broadcasts > 0) đã chặn trước ở hầu hết đường.
    "BROADCAST_UNCERTAIN",
    // R3: với PROTECTIVE/TRAIL, `breaker_blocks` chỉ trả true khi breaker là INTEGRITY ⇒ TUYỆT ĐỐI không retry.
    "CIRCUIT_BREAKER",
    // L12 (công tắc dừng của NGƯỜI VẬN HÀNH — `KILL_SWITCH` trong `.env` hoặc file `HALT` hiện diện):
    // thử lại trong khi công tắc đang bật là vô nghĩa (kết quả y hệt), và tệ hơn: nó biến "dừng" thành
    // một vòng lặp gọi liên tục. **KHÔNG** nằm trong `ALERT_ON_STOP_CODES`: chuông dành cho sự cố BOT tự
    // gặp, còn đây là việc người vận hành CHỦ ĐỘNG làm — rung chuông cho chính họ là làm loãng chuông thật.
    "KILL_SWITCH",
    // ví không có token mà chiến lược TƯỞNG là đang giữ = lệch tồn kho (họ §89 INTEGRITY) — người phải xem
    "INSUFFICIENT_INVENTORY",
    // P7-G (§87 bước 6 + Rule 4): `inventoryRaw` KHÔNG có khoá cho token vào (tra theo ĐỊA CHỈ lowercase).
    // Lỗi KHOÁ/DANH TÍNH của tầng gọi — KHÔNG được mặc định 0 (mặc định 0 = "ví không có token" ⇒ mọi SELL
    // chết, vị thế không thoát được). Thử lại chỉ lặp y hệt ⇒ cấm retry + rung chuông.
    "INVENTORY_KEY_MISSING",
    // C2 (P7 — §146 dòng 3968-3977: "do not blindly retry"): swap ĐÃ ra chain và ĐÃ revert. Nonce đã tiêu,
    // gas đã mất, NGUYÊN NHÂN revert chưa được sửa ⇒ thử lại chỉ phát thêm một tx MỚI.
    "TX_REVERTED",
    "RECEIPT_PORT_MISSING",
    "RECONCILE_PORT_MISSING",
    "GATE_REJECTED", // mã TỔNG HỢP khi cổng từ chối mà không kèm mã: không nhận diện được ⇒ fail-loud
    // (b) lỗi cấu trúc / tất định — cùng đầu vào ⇒ cùng kết quả, retry vô nghĩa
    "MISSING_SIGN_BROADCAST",
    "NOT_AN_EOA",
    "TARGET_NOT_ALLOWED",
    "TOKEN_NOT_ALLOWED",
    "VALUE_NOT_ZERO",
    "INVALID_TX",
    "VERIFY_ENCODED_FAILED",
    "INVALID_INTENT",
    "SLIPPAGE_TOO_HIGH",  // cả hai vế đều lấy từ config ⇒ lỗi cấu hình
    "SIMULATION_NOT_RUN", // phase 'final' của lệnh thoát luôn có attempted=true ⇒ không chạm; vẫn khai
    "GATE_FAILED",        // fallback khi `failed` rỗng (không chạm được) — khai để phủ kín từ vựng
    // R6/§59-§60: chính sách approve — việc của OPERATOR (chạy `cli approve`, nạp thêm vốn, sửa trần).
    "APPROVAL_REQUIRED",
    "APPROVAL_TOO_EXPENSIVE",
    "APPROVAL_CAP_ZERO",
    // B1 (P7 — §60): trần approve NHỎ HƠN lượng của chính lệnh này ⇒ người phải sửa trần/nạp vốn.
    "APPROVAL_CAP_TOO_LOW",
    // B1 lớp 2: approve ĐÃ ra chain nhưng allowance đọc LẠI vẫn thiếu ⇒ thử lại = phát lại approve mù.
    "INSUFFICIENT_ALLOWANCE_AFTER_APPROVE",
    // C1: `approvalGasUnits` < 21 000 (intrinsic gas) ⇒ không thể ký approve hợp lệ — lỗi CẤU HÌNH.
    "APPROVAL_GAS_UNITS_TOO_LOW",
    // B5 (P7 — §58 dòng 1946): tx approve ĐÃ ra chain và biên lai nói REVERT — nonce đã tiêu, gas đã mất.
    "APPROVAL_REVERTED",
    // B5: đã hỏi biên lai tới HẾT BIÊN mà CHƯA biết kết cục tx approve ⇒ tx CÓ THỂ đang bay. Thử lại lúc này
    // chính là "phát lại mù" khi trạng thái chưa rõ — §147 dòng 3986-3988.
    "APPROVE_NOT_CONFIRMED",
    // (c) mã chỉ sinh ở đường ENTRY/TARGET (không thể xuất hiện cho PROTECTIVE_EXIT) — vẫn phân loại tường minh
    "REGIME_BLOCKED",
    "CAPITAL_TOO_LOW",
    "DAILY_LOSS_LIMIT",
    "COOLDOWN",
    "INSUFFICIENT_ECONOMIC_EDGE",
    "EXIT_NOT_READY",
    // ─── B2 (P7): mã của tầng PORT — trạng thái ví/chain KHÔNG tự khỏi, thử lại chỉ lặp y hệt ───
    "INSUFFICIENT_ALLOWANCE_OR_BALANCE", // revert "STF": allowance/số dư thiếu
    "NONCE_ERROR", // lệch nonce = "thế giới không nhất quán" (§89 INTEGRITY) ⇒ không tự thử lại
    "BAD_AMOUNT",  // quoter từ chối chính LƯỢNG của lệnh (quá nhỏ/lớn cho pool) — lỗi tất định
    // ─── mã CHỈ CÓ Ở BẢN RUST (khác TS có chủ ý — xem `build/p9/notes_P9-2.md` §3.3) ───
    // TS: lỗi SQLite (recordIntent/recordTx…) NÉM ra ngoài pipeline ⇒ không cần mã. Rust: engine không được
    // `unwrap()`; lỗi lưu trữ trở thành mã tường minh của lệnh ⇒ CẤM retry + RUNG CHUÔNG (người xem DB/đĩa).
    "STORAGE_ERROR",
    // ─── P9-3 (tầng EVM): nhóm KHỞI ĐỘNG / CẤU HÌNH của đường TIỀN ───
    // Tất định: cùng khoá/cùng URL/cùng allowlist ⇒ cùng kết quả. Thử lại chỉ lặp y hệt ⇒ cấm retry.
    // (Bản TS cũng coi đây là `StartupError` và FAIL STARTUP, không retry — xem §Part F/§3.)
    "BAD_RPC_URL",             // RPC URL không phải URL hợp lệ — lỗi cấu hình
    "RUNTIME_ERROR",           // không dựng được runtime cục bộ cho tầng EVM — lỗi môi trường
    "BAD_PRIVATE_KEY",         // PRIVATE_KEY không dẫn xuất được khoá secp256k1 (§Part F)
    "SIGNER_MISMATCH",         // PRIVATE_KEY dẫn xuất KHÁC WALLET_ADDRESS (bất biến §3)
    "BAD_WALLET_ADDRESS",      // WALLET_ADDRESS không phải địa chỉ 20 byte
    "NATIVE_ETH_NOT_TRADABLE", // D2: native ETH chỉ trả gas, không bao giờ giao dịch
    "UNKNOWN_ASSET",           // tên tài sản không có trong allowlist (§139)
    "ASSET_NOT_TRADABLE",      // allowlist đặt tradable=false ⇒ không được giao dịch
    // P9-3 (điểm khởi động): bất biến "KHÔNG ký/phát khi chưa LIVE" được THI HÀNH, không chỉ ghi chú.
    "PRIVATE_KEY_NOT_EMPTY_WHEN_NOT_LIVE",
    // Không verify được chainId ở startup (§153/§3) — người vận hành phải sửa RPC/cấu hình.
    "CHAIN_NOT_VERIFIED",
    // Không có endpoint RPC nào được cấu hình cho FailoverChainReader — lỗi cấu hình khởi động.
    "NO_RPC_ENDPOINTS",
    // §79 "NO BLIND RETRY": đã CỐ phát cho lệnh này rồi mà còn định phát lần hai ⇒ "có thể đã ghi ra chain"
    // (cùng họ với `BROADCAST_UNCERTAIN`) ⇒ cấm retry + RUNG CHUÔNG cho người đối chiếu chain.
    "BROADCAST_ALREADY_ATTEMPTED",
    // ─── M2 (Arbitrum / Solana hardening) ───
    "ZERO_AMOUNT_OUT_MIN",
    // ─── V5 (Phase 1.2 — V4.2 symbol map) ───
    // Signal symbol không có execution pair khả dụng trên mạng/allowlist (vd Tech trên Arbitrum):
    // lỗi cấu hình tất định ⇒ bỏ qua tín hiệu an toàn, không retry mù.
    "EXEC_PAIR_UNAVAILABLE_ON_NETWORK",
];

/// Dừng sớm vì mã NÀY thì **phải rung chuông**: chúng nghĩa là *"có thể đã ghi ra chain"*, *"thế giới không
/// nhất quán, chờ người sửa"* (§89: lớp INTEGRITY phải alert + cần operator reset), hoặc *"lệnh thoát không
/// gửi được vì lý do con người phải xử lý"*. Các mã không-retry còn lại (`VALUE_NOT_ZERO`, `INVALID_TX`…)
/// là lỗi cấu trúc tất định — dừng là đủ, không ồn.
pub const ALERT_ON_STOP_CODES: &[&str] = &[
    "UNKNOWN_TX_STATE",
    "PENDING_TX_EXISTS",
    "DUPLICATE_INTENT",
    "BALANCE_MISMATCH",
    "CIRCUIT_BREAKER_INTEGRITY",
    // F3 (§147): `broadcast` ném lỗi ⇒ KHÔNG BIẾT tx có ra chain hay không, nonce bị giữ trong làn ⇒ mọi
    // lệnh mới bị `PENDING_TX_EXISTS` chặn. CHỈ NGƯỜI giải quyết được ⇒ phải rung chuông.
    "BROADCAST_UNCERTAIN",
    // breaker chỉ chặn được lệnh thoát khi là INTEGRITY (§89) ⇒ lệnh thoát chết mà không ai biết nếu im.
    "CIRCUIT_BREAKER",
    // ví thiếu token mà chiến lược tưởng đang giữ = lệch tồn kho — cùng họ BALANCE_MISMATCH.
    "INSUFFICIENT_INVENTORY",
    "INVENTORY_KEY_MISSING",
    "RECEIPT_PORT_MISSING",
    "RECONCILE_PORT_MISSING",
    "SLIPPAGE_TOO_HIGH",
    "GATE_REJECTED",
    "APPROVAL_REQUIRED",
    "APPROVAL_TOO_EXPENSIVE",
    "APPROVAL_CAP_ZERO",
    // C2 (§146): tx swap đã revert trên chain — vị thế GẦN NHƯ CHẮC CHẮN vẫn mở.
    "TX_REVERTED",
    "APPROVAL_CAP_TOO_LOW",
    "INSUFFICIENT_ALLOWANCE_AFTER_APPROVE",
    "APPROVAL_GAS_UNITS_TOO_LOW",
    "APPROVAL_REVERTED",
    "APPROVE_NOT_CONFIRMED",
    "INSUFFICIENT_ALLOWANCE_OR_BALANCE",
    "NONCE_ERROR",
    "BAD_AMOUNT",
    // Rust-only: lỗi ghi DB giữa đường ⇒ trạng thái vị thế/tx KHÔNG được ghi lại ⇒ người phải xem ngay.
    "STORAGE_ERROR",
    // P9-3: định phát lần HAI cho cùng một lệnh ⇒ tx có thể đã ra chain, hai tx cho một lệnh là thảm hoạ
    // kế toán ⇒ người phải đối chiếu chain trước khi cho bot chạy tiếp.
    "BROADCAST_ALREADY_ATTEMPTED",
    // ─── M2 (Arbitrum / Solana hardening) ───
    "ZERO_AMOUNT_OUT_MIN",
];

/// Lớp phân loại của một mã §108.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeClass {
    /// Thử lại được (danh sách trắng).
    Retryable,
    /// Cấm thử lại.
    NeverRetry,
    /// **Không** thuộc danh sách nào ⇒ hệ thống sẽ "bỏ cuộc im lặng": phải sửa, không được để lọt.
    Unclassified,
}

/// Chỉ mã trong danh sách trắng mới được thử lại. Mọi thứ khác (kể cả `None`) = dừng.
pub fn is_retryable_exit_code(code: Option<&str>) -> bool {
    matches!(code, Some(c) if RETRYABLE_EXIT_CODES.contains(&c))
}

/// Mã có bị CẤM retry tường minh không.
pub fn is_never_retry(code: &str) -> bool {
    NEVER_RETRY_CODES.contains(&code)
}

/// Mã có phải rung chuông khi dừng không.
pub fn is_alert_on_stop(code: &str) -> bool {
    ALERT_ON_STOP_CODES.contains(&code)
}

/// Phân loại một mã — ĐÚNG MỘT lớp (hoặc `Unclassified` để phép quét/test bắt được).
pub fn classify(code: &str) -> CodeClass {
    if RETRYABLE_EXIT_CODES.contains(&code) {
        CodeClass::Retryable
    } else if NEVER_RETRY_CODES.contains(&code) {
        CodeClass::NeverRetry
    } else {
        CodeClass::Unclassified
    }
}

// ───────────────────────────── Phép QUÉT NGUỒN (tự bắt mã mới) ─────────────────────────────

/// Trần độ dài tên literal hợp lệ cho một mã (`UPPER_SNAKE`, ≥ 3 ký tự như bản TS).
fn is_upper_snake(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 3 {
        return false;
    }
    if !bytes[0].is_ascii_uppercase() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
}

/// Trích mọi LITERAL CHUỖI dạng `UPPER_SNAKE_CASE` trong một file nguồn Rust:
///  - nhận chuỗi thường `"…"` và chuỗi raw `r#"…"#`;
///  - BỎ QUA comment `//` và `/* … */` (comment không phải literal);
///  - bỏ literal ký tự (`'a'`) và vòng đời (`'static`);
///  - kết quả khử trùng + sắp xếp ⇒ TẤT ĐỊNH (không phụ thuộc thứ tự đọc).
pub fn upper_snake_literals(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        // comment dòng
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // comment khối
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // chuỗi raw: r"…" hoặc r#"…"# (nhiều #)
        if c == b'r' {
            let mut j = i + 1;
            let mut hashes = 0usize;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                let mut k = j + 1;
                let mut closed = None;
                while k < bytes.len() {
                    if bytes[k] == b'"' {
                        let mut h = 0usize;
                        while h < hashes && k + 1 + h < bytes.len() && bytes[k + 1 + h] == b'#' {
                            h += 1;
                        }
                        if h == hashes {
                            closed = Some((k, k + 1 + hashes));
                            break;
                        }
                    }
                    k += 1;
                }
                if let Some((s, e)) = closed {
                    let body = &text[j + 1..s];
                    for line in body.lines() {
                        let t = line.trim();
                        // Chuỗi raw nhiều dòng (SQL): nhặt token UPPER_SNAKE đứng riêng.
                        if is_upper_snake(t) {
                            found.push(t.to_string());
                        }
                    }
                    i = e;
                    continue;
                }
            }
        }
        // chuỗi thường
        if c == b'"' {
            let mut j = i + 1;
            let mut buf = String::new();
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    closed = true;
                    break;
                }
                j += 1;
            }
            if closed {
                buf.push_str(&text[i + 1..j]);
            }
            if closed && is_upper_snake(&buf) {
                found.push(buf);
            }
            i = if closed { j + 1 } else { bytes.len() };
            continue;
        }
        i += 1;
    }
    found.sort();
    found.dedup();
    found
}

/// Mã/literal KHÔNG phải mã lỗi §108 — allowlist TƯỜNG MINH kèm LÝ DO (như `NON_ERROR_LITERALS` của bản TS).
/// Thêm một literal vào đây là một QUYẾT ĐỊNH, không phải một lần né test.
pub const NON_ERROR_LITERALS: &[(&str, &str)] = &[
    ("TRUE", "literal bool trong kiểm STRICT KILL_SWITCH (config.rs) — không phải mã lỗi §108"),
    ("FALSE", "literal bool đối xứng với TRUE — không phải mã lỗi §108"),
    // ── tên LOẠI INTENT (§68) ──
    ("ENTRY", "tên loại intent (§68)"),
    ("TARGET_EXIT", "tên loại intent (§68)"),
    ("TRAIL_EXIT", "tên loại intent (§68)"),
    ("PROTECTIVE_EXIT", "tên loại intent (§68)"),
    // ── giá trị trường `side` trong bảng `trades` (§4) — BUY/SELL/EXIT là phía giao dịch, KHÔNG phải mã lỗi ──
    ("BUY", "giá trị `side` của hàng `trades` (§4) — phía mua"),
    ("SELL", "giá trị `side` của hàng `trades` (§4) — phía bán"),
    ("EXIT", "giá trị `side` của hàng `trades` (§4) — phía thoát"),
    // ── LỚP breaker (§89) ──
    ("INTEGRITY", "tên LỚP breaker (§89)"),
    ("OPERATIONAL", "tên LỚP breaker (§89)"),
    // ── mã KÍCH breaker: là nguyên nhân rủi ro, KHÔNG phải `reason.code` của pipeline §108 ──
    ("DRAWDOWN_SOFT", "mã kích breaker §90 (ngưỡng mềm) — không phải mã lý do của pipeline"),
    ("DRAWDOWN_HARD", "mã kích breaker §90 (ngưỡng cứng)"),
    ("DRAWDOWN_EMERGENCY", "mã kích breaker §90 (khẩn cấp)"),
    ("MAX_CONSECUTIVE_LOSSES", "mã kích breaker §91 (chuỗi thua)"),
    ("DATA_INVALID", "mã kích breaker §89 (dữ liệu không hợp lệ)"),
    ("DUPLICATE_EXECUTION", "mã kích breaker §89 (phát trùng)"),
    // ── TRẠNG THÁI trong DB (§87/§120) — không phải mã lỗi ──
    ("LOCKED", "trạng thái intent đang giữ khoá (§87)"),
    ("DONE", "trạng thái cuối của intent (§87)"),
    ("FAILED", "trạng thái cuối của intent (§87)"),
    ("PENDING", "trạng thái hàng `txs`/intent trong DB"),
    ("BROADCAST", "trạng thái hàng `txs` trong DB (§87/§120)"),
    ("UNKNOWN", "trạng thái hàng `txs` khi chưa xác định được (§123)"),
    ("FILLED", "trạng thái hàng `txs` (đã mine thành công)"),
    ("REVERTED", "trạng thái hàng `txs` (tx được mine nhưng revert)"),
    ("OPEN", "trạng thái hàng `cycles` (B8: tối đa MỘT cycle OPEN)"),
    // ── giá trị `MODE` (§134) ──
    ("DRY_RUN", "giá trị `MODE` (§134)"),
    ("PAPER", "giá trị `MODE` (§134)"),
    ("LIVE", "giá trị `MODE` (§134)"),
    // ── BƯỚC phục hồi (§88) + kết cục phục hồi (§121) ──
    ("PROTECT", "tên BƯỚC phục hồi (§88)"),
    ("RECONCILE", "tên BƯỚC phục hồi (§88)"),
    ("ALLOW_ENTRY", "tên BƯỚC phục hồi (§88)"),
    ("NOTHING", "kết cục phục hồi: không có tx chưa giải quyết"),
    ("MIXED", "kết cục phục hồi §121 (vừa FILLED vừa UNKNOWN)"),
    // ── NHÃN của bước pipeline (ghi vào `trace`, KHÔNG phải nhánh "bỏ cuộc") ──
    ("NOT_APPLICABLE_E1", "bước 16 (mô phỏng qua API) SKIP dưới tuyến E1"),
    ("DEFERRED_TO_CAPITAL_GATE", "bước 6 khi BUY thiếu tồn kho: cổng VỐN mới là nơi chặn (B13)"),
    ("RECEIPT_NOT_FOUND", "bước 21 khi chưa thấy biên lai — CHƯA kết luận thất bại (§123)"),
    // ── KÝ HIỆU token (allowlist) — TUYỆT ĐỐI không dùng làm khoá tồn kho (Rule 4: khoá theo ĐỊA CHỈ) ──
    ("WETH", "ký hiệu token từ allowlist (tên hiển thị, không phải khoá tồn kho)"),
    ("USDT0", "ký hiệu token từ allowlist (tên hiển thị, không phải khoá tồn kho)"),
    // ── TÊN SỰ KIỆN log ──
    ("TIER_CHANGE", "TÊN SỰ KIỆN log (§C12.2) — không phải mã lỗi"),
    ("RECOVERY_GATE", "TÊN SỰ KIỆN ghi vào bảng `events` (§88/L12) — trạng thái cổng phục hồi; không phải mã lỗi"),
    // ── CÔNG TẮC DỪNG (§L12/F.10): tên file + nhãn hiển thị + khoá cấu hình, KHÔNG phải mã lỗi §108
    //    (mã lý do của công tắc là `KILL_SWITCH` — đã khai trong `NEVER_RETRY_CODES`) ──
    ("HALT", "TÊN FILE công tắc dừng (`HALT_FILE`) + nhãn hiển thị của `StopReason` (§L12/§166)"),
    ("HALT_FILE", "khoá biến môi trường §169 (đường dẫn file HALT)"),
    ("IDLE", "nhãn `IDLE` của công tắc dừng khi KHÔNG bật — chỉ báo §166, không phải mã lỗi"),
    // ── VẾ của lệnh (§68) — bản TS khai trong nhóm `gates.ts` ──
    ("BUY", "tên VẾ của lệnh (§68 `Side`) — không phải mã lỗi"),
    ("SELL", "tên VẾ của lệnh (§68 `Side`) — không phải mã lỗi"),
    // ── harness_p9_5.rs: tên cột/dòng đầu ra của bảng đối chiếu vi sai — KHÔNG phải mã lỗi §108 ──
    ("CONFIG", "tên dòng tham số đầu ra của `harness_p9_5.rs` (hợp đồng đối chiếu) — không phải mã lỗi"),
    ("HOLD", "giá trị `intentType` khi không có ý định giao dịch — không phải mã lỗi §108"),
    // ── LỚP TIER (§J.2/J.5) — LÝ DO đổi tier trong dòng log `TIER_CHANGE` (đối chiếu `tier.ts` của TS) ──
    ("UPGRADE_CONFIRMED", "lý do LÊN tier (đủ streak) — nhãn của dòng log, không phải mã lỗi §108"),
    ("DOWNGRADE_IMMEDIATE", "lý do XUỐNG tier (tức thời) — nhãn của dòng log, không phải mã lỗi §108"),
    // ── LỚP STRATEGY (Part D) — mã LÝ DO QUYẾT ĐỊNH của `exits.rs`/`grid.rs`: đi qua `CycleDecision.reason`
    //    của tầng runner, KHÔNG BAO GIỜ vào `PipelineResult.reason.code` (bản TS khai ở nhóm (9)) ──
    ("WAIT_EXIT", "lý do QUYẾT ĐỊNH của `exits.rs` (chưa đủ điều kiện thoát) — không phải mã lỗi §108"),
    ("NO_POSITION", "lý do QUYẾT ĐỊNH của `exits.rs` (không có vị thế để thoát)"),
    ("STOP_ATR", "lý do QUYẾT ĐỊNH của `exits.rs` (chạm stop theo ATR)"),
    ("TIME_STOP", "lý do QUYẾT ĐỊNH của `exits.rs` (hết thời gian giữ)"),
    ("REGIME_EXIT", "lý do QUYẾT ĐỊNH của `exits.rs` (đổi regime)"),
    ("TRAIL_GIVEBACK", "lý do QUYẾT ĐỊNH của `exits.rs` (trailing đã nhả)"),
    ("TARGET_HIT", "lý do QUYẾT ĐỊNH của `exits.rs` (chạm mục tiêu)"),
    ("FLAT", "phân loại VỊ THẾ của `exits.rs` (đứng ngoài) — không phải mã lỗi"),
    ("LONG", "phân loại VỊ THẾ của `exits.rs` (đang giữ) — không phải mã lỗi"),
    ("CORRUPT", "phân loại VỊ THẾ lạ của `exits.rs` (dữ liệu không nhận diện được ⇒ coi là DATA_INVALID)"),
    ("CENTER_INVALID", "lý do QUYẾT ĐỊNH của `grid.rs` (tâm lưới không hợp lệ)"),
    ("DISPLACEMENT_EXCEEDS_ATR", "lý do QUYẾT ĐỊNH của `grid.rs` (lệch quá ATR)"),
    ("DISPLACEMENT_WITHIN_THRESHOLD", "lý do QUYẾT ĐỊNH của `grid.rs` (lệch trong ngưỡng)"),
    ("RECENTER_COOLDOWN", "lý do QUYẾT ĐỊNH của `grid.rs` (còn hạn chờ dựng lại lưới)"),
    ("REGIME_CHANGED", "lý do QUYẾT ĐỊNH của `grid.rs` (regime đổi)"),
    // ── LỚP STRATEGY (`capital.rs`): mã LÝ DO QUYẾT ĐỊNH về KÍCH THƯỚC lệnh — cùng họ với `exits.rs`/`grid.rs`
    //    ở trên, đi qua `CycleDecision.reason`, không vào `PipelineResult.reason.code` ──
    ("ABOVE_LIVE_CAP", "lý do QUYẾT ĐỊNH của `capital.rs` (vượt trần vốn LIVE) — không phải mã lỗi §108"),
    ("ORDER_BELOW_MIN_ORDER", "lý do QUYẾT ĐỊNH của `capital.rs` (dưới lệnh tối thiểu)"),
    ("SELL_NO_INVENTORY", "lý do QUYẾT ĐỊNH của `capital.rs` (bán khi không có tồn kho)"),
    // ── LỚP STRATEGY (`cycle_runner.rs`): mã LÝ DO QUYẾT ĐỊNH của runner chu kỳ — đi qua `CycleDecision.reason`,
    //    KHÔNG BAO GIỜ vào `PipelineResult.reason.code` (bản TS khai ở nhóm (9) của `exit.retry.test.ts`) ──
    ("DATA_INSUFFICIENT", "lý do QUYẾT ĐỊNH của `cycle_runner.rs` (thiếu dữ liệu để quyết định) — không phải mã lỗi §108"),
    ("ENTRY_READY", "lý do QUYẾT ĐỊNH của `cycle_runner.rs` (sẵn sàng ENTRY) — không phải mã lỗi §108"),
    ("INVALID_AMOUNT", "lý do QUYẾT ĐỊNH của `cycle_runner.rs` (cỡ lệnh raw = 0) — không phải mã lỗi §108"),
    ("WAIT_BUY_LEVEL", "lý do QUYẾT ĐỊNH của `cycle_runner.rs` (chờ giá chạm mức MUA) — không phải mã lỗi §108"),
    // ── KHOÁ CẤU HÌNH (§169) — bản Rust đọc bằng CHUỖI (`env::var`/`map.get`), còn bản TS đọc bằng
    //    `process.env.X` (truy cập thuộc tính) nên KHÔNG sinh literal ⇒ bản TS không cần khai nhóm này ──
    ("MODE", "khoá biến môi trường §169"),
    ("NETWORK", "khoá biến môi trường mạng (R4)"),
    ("CHAIN_ID", "khoá biến môi trường chain id (R4)"),
    ("PRIVATE_KEY", "khoá biến môi trường §169 (chỉ ĐỌC để kiểm tra rỗng — giá trị không bao giờ ra khỏi config)"),
    ("RPC_URL_PRIMARY", "khoá biến môi trường §169"),
    ("RPC_URL_FALLBACK", "khoá biến môi trường RPC dự phòng"),
    ("ARB_RPC_PRIMARY", "khoá biến môi trường RPC chính Arbitrum (V3)"),
    ("ARB_RPC_FALLBACK_1", "khoá biến môi trường RPC dự phòng 1 Arbitrum (V3)"),
    ("ARB_RPC_FALLBACK_2", "khoá biến môi trường RPC dự phòng 2 Arbitrum (V3)"),
    ("DASHBOARD_HOST", "khoá biến môi trường §169"),
    ("DASHBOARD_PORT", "khoá biến môi trường §169"),
    ("DASHBOARD_AUTH_TOKEN", "khoá biến môi trường §169"),
    // ── spec rotation §5.3: khoá + giá trị xác nhận LIVE rõ ràng (`config.rs::live_confirmed`) ──
    ("LIVE_CONFIRM", "khoá biến môi trường xác nhận LIVE (spec rotation §5.3) — không phải mã lỗi"),
    ("CONFIRM_LIVE", "GIÁ TRỊ duy nhất của `LIVE_CONFIRM` được coi là xác nhận LIVE — không phải mã lỗi"),
    // ── V3 ENGINE (`v3_engine.rs` & `db.rs`): khoá cấu hình, nhãn quyết định, tên sự kiện V3 ──
    ("V3_ORDER_SIZE_PCT", "khoá biến môi trường cấu hình V3 (tỷ lệ vốn mỗi lệnh)"),
    ("V3_HARD_SL_BPS", "khoá biến môi trường cấu hình V3 (hard stop-loss bps)"),
    ("V3_TRAIL_ACTIVATE_BPS", "khoá biến môi trường cấu hình V3 (ngưỡng kích hoạt trailing stop)"),
    ("V3_TRAIL_DISTANCE_BPS", "khoá biến môi trường cấu hình V3 (khoảng cách trailing stop)"),
    ("MAX_SLIPPAGE_BPS", "khoá biến môi trường cấu hình V3 (trần trượt giá <= 50 bps)"),
    ("CIRCUIT_BREAKER_SL_STREAK", "khoá biến môi trường cấu hình V3 (số SL liên tiếp kích hoạt breaker)"),
    ("CIRCUIT_BREAKER_LOCK_H", "khoá biến môi trường cấu hình V3 (số giờ khoá breaker)"),
    ("V3_SL_COOLDOWN_H", "khoá biến môi trường cấu hình V3 (cooldown sau SL)"),
    ("V3_TP_COOLDOWN_H", "khoá biến môi trường cấu hình V3 (cooldown sau TP)"),
    ("VOL_SHOCK_MAX_1H_PCT", "khoá biến môi trường cấu hình V3 (ngưỡng biến động 1H)"),
    ("MAX_GAS_USD_PER_TX", "khoá biến môi trường cấu hình V3 (trần gas L2 mỗi tx)"),
    ("HARD_STOP_LOSS", "lý do thoát vị thế của chiến lược V3 (`ExitReason::HardStopLoss`)"),
    ("TRAILING_STOP", "lý do thoát vị thế của chiến lược V3 (`ExitReason::TrailingStop`)"),
    ("TAKE_PROFIT", "lý do chốt lời vị thế của chiến lược V3 (`ExitReason::TakeProfit`)"),
    ("MACRO_TREND_BREAK", "lý do thoát vị thế của chiến lược V3 (`ExitReason::MacroTrendBreak`)"),
    ("COOLDOWN_ACTIVE", "lý do đứng ngoài của chiến lược V3 (đang trong thời gian cooldown)"),
    ("GAS_SPIKE_GUARD", "lý do đứng ngoài của chiến lược V3 (gas L2 vượt ngưỡng)"),
    ("VOLATILITY_STORM_SHIELD", "lý do đứng ngoài của chiến lược V3 (ATR14 vượt ngưỡng bão biến động)"),
    ("MACRO_CASH_SHIELD_USDT", "lý do đứng ngoài của chiến lược V3 (Cash Shield giữ USDT)"),
    ("BEAR_IMPULSE_BLOCKED", "lý do đứng ngoài của chiến lược V3 (-DI áp đảo +DI)"),
    ("WAIT_PULLBACK_GREEN", "lý do đứng ngoài của chiến lược V3 (chờ nến xanh pullback chạm EMA168)"),
    ("EQUITY_TOO_LOW", "lý do đứng ngoài của chiến lược V3 (vốn khả dụng quá nhỏ)"),
    ("V3_BUY", "tên sự kiện V3 ghi vào bảng `events` khi mở vị thế"),
    ("V3_EXIT", "tên sự kiện V3 ghi vào bảng `events` khi đóng vị thế"),
    ("WAIT_GRID_LEVEL", "lý do đứng ngoài của chiến lược V3 Grid (chờ giá chạm mức lưới)"),
    ("HYBRID", "tên hồ sơ chiến lược V3 (StrategyProfile::Hybrid)"),
    ("TREND_ONLY", "tên hồ sơ chiến lược V3 (StrategyProfile::TrendOnly)"),
    ("GRID", "tên hồ sơ chiến lược V3 (StrategyProfile::Grid)"),
    ("SPOT_GRID", "alias tên hồ sơ chiến lược V3 Grid"),
    ("V3_STRATEGY_PROFILE", "tên biến môi trường chọn hồ sơ chiến lược V3"),
    ("V3_CAPITAL_MODE", "tên biến môi trường chọn chế độ vốn V3"),
    ("AUTO", "giá trị CapitalMode::Auto"),
    ("MANUAL", "giá trị CapitalMode::Manual"),
    ("MICRO", "nhãn tier vốn V3 (< $200)"),
    ("SMALL", "nhãn tier vốn V3 ($200-$2k)"),
    ("MEDIUM", "nhãn tier vốn V3 ($2k-$10k)"),
    ("LARGE", "nhãn tier vốn V3 ($10k-$50k)"),
    ("WHALE", "nhãn tier vốn V3 (> $50k)"),
    ("UPPERCASE", "thuộc tính serde rename_all"),
    ("SCREAMING_SNAKE_CASE", "thuộc tính serde rename_all"),
    // ── V4 ENGINE (`v4_*.rs`): nhãn regime, quyết định và lý do V4 ──
    ("TREND_UP", "nhãn regime V4 (`V4Regime::TrendUp`)"),
    ("RANGE_MR", "nhãn regime V4 (`V4Regime::RangeMr`)"),
    ("VOL_EXPANSION", "nhãn regime V4 (`V4Regime::VolExpansion`)"),
    ("BEAR_SHIELD", "nhãn regime V4 (`V4Regime::BearShield`)"),
    ("CHANDELIER_STOP", "lý do thoát vị thế V4 (`V4ExitReason::ChandelierStop`)"),
    ("REGIME_SHIELD", "lý do thoát vị thế V4 (`V4ExitReason::RegimeShield`)"),
    ("NO_TRADE", "nhãn hành động V4 khi đứng ngoài (`V4Action::action_label`)"),
    ("TRAIL_ARMED_HOLD", "lý do giữ vị thế V4 khi Chandelier trailing đã kích hoạt"),
    ("POSITION_HOLD", "lý do giữ vị thế V4"),
    ("WARMUP_INSUFFICIENT", "lý do đứng ngoài V4 khi chưa đủ 505 nến warm-up"),
    ("VOL_EXPANSION_SHIELD", "lý do đứng ngoài V4 trong chế độ Cash Shield biến động cao"),
    ("BEAR_SHIELD_ACTIVE", "lý do đứng ngoài V4 trong chế độ Cash Shield thị trường giảm"),
    ("WAIT_PULLBACK", "lý do đứng ngoài V4 chờ nhịp pullback trong xu hướng tăng"),
    ("TREND_PULLBACK_ENTRY", "lý do vào lệnh V4 theo pullback xu hướng tăng"),
    ("WAIT_RANGE_SETUP", "lý do đứng ngoài V4 chờ điều kiện mean-reversion"),
    ("RANGE_MR_ENTRY", "lý do vào lệnh V4 mean-reversion trong vùng đi ngang"),
    ("HOLD_OPEN_DD_HALT", "nhãn lý do giữ vị thế đang mở khi danh mục chạm ngưỡng dừng drawdown V4"),
    ("KEEP_HYSTERESIS_BUFFER", "nhãn lý do giữ cặp đang mở trong vùng đệm hysteresis V4"),
    ("NEGATIVE_MOMENTUM_FILTER", "nhãn lý do lọc bỏ cặp có động lượng tương đối âm trong luân chuyển V4"),
    ("OUT_OF_TOP_K", "nhãn lý do cặp nằm ngoài top-K luân chuyển danh mục V4"),
    ("PORTFOLIO_DD_HALT", "mã legacy (< V4.2): chặn mở vị thế mới khi drawdown danh mục vượt ngưỡng; V4.2 không còn halt cứng"),
    ("PORTFOLIO_DD_LIMIT", "nhãn cảnh báo drawdown danh mục vượt `max_portfolio_dd` V4.2 (chỉ cảnh báo, không halt)"),
    ("DD_REARM", "nhãn legacy (< V4.2): re-arm sau DD halt (V4.2 đã bỏ)"),
    ("TREND_RECOVERY", "nhãn legacy (< V4.2): DD_REARM do thị trường hồi phục xu hướng"),
    ("MAX_WAIT", "nhãn legacy (< V4.2): DD_REARM do chờ quá dd_rearm_max_days"),
    ("SELECTED_TOP_K", "nhãn lý do cặp được chọn trong top-K luân chuyển danh mục V4"),
    ("SECTOR_CAP_REACHED", "nhãn lý do cặp đủ điều kiện nhưng bị chặn bởi sector cap V4 rotation"),
    ("BELOW_RS_THRESHOLD", "nhãn lý do cặp dưới ngưỡng relative strength tối thiểu V4 rotation"),
    ("INVALID_VOLATILITY", "nhãn lý do cặp không có volatility hợp lệ để phân bổ V4 rotation"),
    ("STALE_DATA", "nhãn lý do dữ liệu nến cặp quá hạn (stale) trong V4 rotation"),
    ("CASH_SHIELD_BELOW_EMA50", "nhãn lý do cặp dưới EMA50 — Cash Shield V4 rotation"),
    ("BALANCED_BASKET", "mã khuyến nghị Pair Selection Advisor: cấu trúc rổ cân bằng"),
    ("TOO_MANY_CRYPTO", "mã khuyến nghị Pair Selection Advisor: quá nhiều mã Crypto đồng pha"),
    ("TOO_FEW_TECH", "mã khuyến nghị Pair Selection Advisor: thiếu mã Tech phân hóa"),
    ("CRYPTO_ONLY", "mã khuyến nghị Pair Selection Advisor: rổ chỉ có Crypto"),
    ("BASKET_TOO_LARGE", "mã khuyến nghị Pair Selection Advisor: rổ > 20 mã quá tải N6000"),
    ("CRYPTO_TECH_CORE", "id preset rổ khuyến nghị 3 Crypto + 8 Tech"),
    ("CRYPTO_TECH_EXPANDED", "id preset rổ mở rộng 3 Crypto + 12 Tech"),
    ("CRYPTO_4H_TREND_ONLY", "id preset chỉ Crypto chiến lược Donchian 4H"),
    ("ROTATION_1D", "tên strategy preset rotation 1D trong preset rổ"),
    ("DONCHIAN_4H", "tên strategy preset Donchian 4H trong preset rổ"),
    ("DONCHIAN_ENTRY", "nhãn chân vào lệnh của backtest Donchian 4H"),
    ("DONCHIAN_EXIT", "nhãn chân thoát kênh Donchian của backtest Donchian 4H"),
    ("ATR_STOP", "nhãn chân thoát trailing ATR stop của backtest Donchian 4H"),
    ("AAPL", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("AMD", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("AMZN", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("AVGO", "ticker cổ phiếu Tech trong preset rotation mở rộng"),
    ("CRM", "ticker cổ phiếu Tech trong danh sách phân loại"),
    ("GLD", "ticker vàng — không bao giờ đưa vào preset khuyến nghị"),
    ("GOOGL", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("META", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("MSFT", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("NFLX", "ticker cổ phiếu Tech trong preset rotation mở rộng"),
    ("NVDA", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("ORCL", "ticker cổ phiếu Tech trong danh sách phân loại"),
    ("PLTR", "ticker cổ phiếu Tech trong preset rotation mở rộng"),
    ("QCOM", "ticker cổ phiếu Tech trong danh sách phân loại"),
    ("SLV", "ticker bạc — không bao giờ đưa vào preset khuyến nghị"),
    ("SPCX", "ticker pre-IPO tokenized trong test phân loại (Other)"),
    ("ANT", "ticker pre-IPO tokenized (Anthropic) trong test phân loại (Other)"),
    ("SPY", "ticker ETF S&P 500 token hoá — phân loại Other, không phải Crypto"),
    ("QQQ", "ticker ETF Nasdaq 100 token hoá — phân loại Other, không phải Crypto"),
    ("COIN", "ticker cổ phiếu Coinbase token hoá — phân loại Other, không phải Crypto"),
    ("MSTR", "ticker cổ phiếu MicroStrategy token hoá — phân loại Other, không phải Crypto"),
    ("CRCL", "ticker cổ phiếu Circle token hoá — phân loại Other, không phải Crypto"),
    ("TSLA", "ticker cổ phiếu Tech trong preset/backtest rotation"),
    ("TSM", "ticker cổ phiếu Tech trong preset rotation mở rộng"),
    ("USD", "hậu tố quote crypto (BTC-USD) trong phân loại sector"),
    // ── KHÁC ──
    ("SOL", "tên tài sản native Solana (R4)"),
    ("CARGO_PKG_VERSION", "tên BIẾN của `env!(…)` trong `lib.rs` — không phải mã lỗi"),
    // ── P9-3 (tầng EVM) — literal KHÔNG phải mã lỗi §108 ──
    ("EOA", "tên LOẠI ví (`WalletKind::as_str`) — phân loại danh tính, không phải mã lỗi"),
    ("CONTRACT", "tên LOẠI ví (`WalletKind::as_str`)"),
    ("EIP7702", "tên LOẠI ví (`WalletKind::as_str`) — EOA đã uỷ quyền"),
    ("ETH", "tên tài sản trong test `assert_not_native_eth` (D2)"),
    ("ARB", "tên tài sản LẠ trong test allowlist (§139: không có trong allowlist)"),
    ("USDC", "tên tài sản `tradable=false` trong test allowlist"),
    ("STF", "MẢNH chuỗi revert THẬT của router (`Safe Transfer From failed`) — đối chiếu oracle, không phải mã §108"),
    ("SPL", "MẢNH chuỗi revert THẬT của pool (`sqrt price limit`) — đối chiếu oracle, không phải mã §108"),
    ("QUOTE_DECODE_ERROR", "TIỀN TỐ CHẨN ĐOÁN của tầng đọc chain (bản TS cũng chỉ `throw new Error`) — pipeline ánh xạ thành `QUOTE_ERROR`"),
    ("POOL_DECODE_ERROR", "TIỀN TỐ CHẨN ĐOÁN khi giải mã `getPool` — không phải mã §108"),
    ("LIQUIDITY_DECODE_ERROR", "TIỀN TỐ CHẨN ĐOÁN khi giải mã `liquidity()` — không phải mã §108"),
    ("ARGX_LIVE_READ_RPC", "TÊN BIẾN MÔI TRƯỜNG bật smoke-test CHỈ-ĐỌC cần mạng (test bị `#[ignore]`) — không phải mã lỗi"),
    ("CARGO_MANIFEST_DIR", "tên BIẾN của `env!(…)` (đường dẫn crate) — không phải mã lỗi"),
    ("TIMEFRAMES_T0", "KHOÁ cấu hình §169 (thiếu trong spec ⇒ có fallback) — nhắc trong test, không phải mã lỗi"),
    ("TIMEFRAMES_T3", "KHOÁ cấu hình §169 — nhắc trong test, không phải mã lỗi"),
    ("OFF", "GIÁ TRỊ PRAGMA của SQLite (`foreign_keys = OFF` trong test) — không phải mã lỗi"),
    ("COMMENT", "nhãn GIẢ trong test của chính phép quét (chứng minh comment KHÔNG bị nhặt) — không phải mã lỗi"),
    ("MA_KHONG_TON_TAI", "mã GIẢ trong test của chính `error_codes.rs` — chứng minh mã LẠ KHÔNG được coi là retry được"),
    // ── M2 (SQLite v4, 12-State Order FSM, Allowlists, Solana Hardening) ──
    ("CREATED", "trạng thái Order FSM khởi tạo (§2)"),
    ("QUOTED", "trạng thái Order FSM đã báo giá (§2)"),
    ("APPROVED", "trạng thái Order FSM đã duyệt / allowance sẵn sàng (§2)"),
    ("SIGNED", "trạng thái Order FSM đã ký cục bộ (§2)"),
    ("CONFIRMING", "trạng thái Order FSM đang chờ xác nhận trên chain (§2)"),
    ("CONFIRMED", "trạng thái Order FSM đã xác nhận trên chain (§2)"),
    ("EXPIRED", "trạng thái Order FSM đã quá hạn blockhash (§2)"),
    ("CANCELLED", "trạng thái Order FSM đã huỷ (§2)"),
    ("RECONCILED", "trạng thái Order FSM đã đối soát số dư ví (§2)"),
    ("RUNNING", "trạng thái job WFO đang chạy trong `wfo_runs`"),
    ("COMPLETED", "trạng thái job WFO đã hoàn thành trong `wfo_runs`"),
    ("WBTC", "ký hiệu token allowlist Arbitrum trong test"),
    ("WSOL", "ký hiệu token allowlist Solana trong test"),
    ("USDT", "ký hiệu token allowlist Solana trong test"),
    ("SOLANA", "tên mạng Solana viết hoa trong test chuẩn hoá `pair_states`"),
    ("SOLANA_RPC_PRIMARY", "khoá biến môi trường RPC chính Solana"),
    ("SOLANA_RPC_FALLBACK_1", "khoá biến môi trường RPC dự phòng 1 Solana"),
    ("SOLANA_RPC_FALLBACK_2", "khoá biến môi trường RPC dự phòng 2 Solana"),
    ("SOLANA_RPC_URL", "khoá biến môi trường RPC Solana dự phòng mặc định"),
    ("SUPERSECRET", "chuỗi bí mật giả lập trong test ẩn URL RPC Solana"),
    ("OTHERSECRET", "chuỗi bí mật giả lập trong test ẩn URL RPC Solana"),
    // ── V5 Phase 2.1 — secret_store DPAPI ──
    ("SOLANA_PRIVATE_KEY", "khoá biến môi trường chứa secret (mã hóa DPAPI — không phải mã lỗi §108)"),
    ("TELEGRAM_BOT_TOKEN", "khoá biến môi trường chứa secret (mã hóa DPAPI — không phải mã lỗi §108)"),
    ("SUPABASE_SERVICE_ROLE_KEY", "khoá biến môi trường chứa secret (mã hóa DPAPI — không phải mã lỗi §108)"),
    ("WALLET_ADDRESS", "khoá biến môi trường địa chỉ ví trong test secret_store — không phải mã lỗi"),
    ("PLAINTEXT_SECRET_DETECTED", "mã CẢNH BÁO Dashboard khi secret còn plaintext — không phải mã lỗi exit §108"),
];

/// Danh sách literal được allowlist (tên, lý do).
pub fn non_error_literal_names() -> Vec<&'static str> {
    NON_ERROR_LITERALS.iter().map(|(n, _)| *n).collect()
}

/// Một literal chưa phân loại: `<file>: <LITERAL>` (đã sắp xếp ⇒ tất định).
pub type Unclassified = Vec<String>;

/// Phép quét DÙNG CHUNG: trả về các literal CHƯA được phân loại trong tập file đã cho.
///
/// `files` là các cặp `(đường dẫn hiển thị, nội dung)` để test có thể chạy trên bản COPY/đảo ngược.
pub fn scan_unclassified(files: &[(String, String)], allowed: &[&str]) -> Unclassified {
    let mut out: Unclassified = Vec::new();
    for (name, text) in files {
        for lit in upper_snake_literals(text) {
            if classify(&lit) != CodeClass::Unclassified {
                continue;
            }
            if allowed.contains(&lit.as_str()) {
                continue;
            }
            out.push(format!("{name}: {lit}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn src_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
    }

    /// Mọi file `.rs` dưới `engine/src` (đường dẫn tương đối kiểu POSIX, ĐÃ SẮP XẾP ⇒ tất định).
    fn source_files() -> Vec<(String, String)> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("đọc {} lỗi: {e}", dir.display()))
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for p in entries {
                if p.is_dir() {
                    walk(&p, root, out);
                } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    let text = std::fs::read_to_string(&p).unwrap();
                    out.push((rel, text));
                }
            }
        }
        let root = src_dir();
        let mut out = Vec::new();
        walk(&root, &root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn every_literal_in_source_is_classified() {
        let files = source_files();
        assert!(files.len() >= 8, "phải quét được các module của engine");
        let unclassified = scan_unclassified(&files, &non_error_literal_names());
        assert!(
            unclassified.is_empty(),
            "literal chưa phân loại (phải thêm vào RETRYABLE_EXIT_CODES/NEVER_RETRY_CODES hoặc khai rõ vì \
             sao KHÔNG phải mã lỗi trong NON_ERROR_LITERALS):\n{}",
            unclassified.join("\n")
        );
    }

    #[test]
    fn scan_detects_new_unclassified_code() {
        // Tự-kiểm-chứng: một mã MỚI không có trong bất kỳ danh sách nào ⇒ quét phải thấy (nếu không, phép
        // quét là "test trang trí" — đúng lỗ mà review P7 mục B2 đã bắt được ở bản TS).
        let fake = vec![(
            "engine/src/fake.rs".to_string(),
            "fn f() -> &'static str { \"BRAND_NEW_UNCLASSIFIED_CODE\" }".to_string(),
        )];
        let found = scan_unclassified(&fake, &non_error_literal_names());
        assert_eq!(
            found,
            vec!["engine/src/fake.rs: BRAND_NEW_UNCLASSIFIED_CODE".to_string()]
        );
    }

    #[test]
    fn scan_ignores_comments_and_non_code_strings() {
        let text = r##"
            // DAY_KHONG_PHAI_MA_TRONG_COMMENT
            /* MOT_MA_KHAC_TRONG_COMMENT */
            const A: &str = "STALE_QUOTE"; // mã THẬT (đã phân loại)
            let c = 'X';
            let lt: &'static str = "static";
            let mixed = "MixedCase";
            // Chuỗi RAW nhiều dòng (mở rộng của bản Rust so với TS): token UPPER_SNAKE ĐỨNG RIÊNG trên một
            // dòng mới được nhặt.
            let sql = r#"
                PENDING
                BROADCAST
            "#;
            // SQL NỘI DÒNG thì KHÔNG nhặt — giống bản TS: literal phải là TRỌN VẸN một mã, không phải một
            // mảnh nằm trong câu SQL (`state IN ('UNKNOWN')`).
            let inline_sql = r#"SELECT 1 WHERE state IN ('UNKNOWN')"#;
        "##;
        let lits = upper_snake_literals(text);
        assert!(lits.contains(&"STALE_QUOTE".to_string()));
        assert!(lits.contains(&"PENDING".to_string()));
        assert!(lits.contains(&"BROADCAST".to_string()));
        assert!(
            !lits.iter().any(|l| l == "UNKNOWN"),
            "`UNKNOWN` chỉ nằm trong câu SQL nội dòng ⇒ KHÔNG phải literal trọn vẹn"
        );
        assert!(!lits.iter().any(|l| l.contains("COMMENT")));
        assert!(!lits.iter().any(|l| l == "MixedCase"));
    }

    #[test]
    fn scan_deterministic_independent_of_file_order() {
        let files = source_files();
        let a = scan_unclassified(&files, &non_error_literal_names());
        let mut reversed = files.clone();
        reversed.reverse();
        let b = scan_unclassified(&reversed, &non_error_literal_names());
        assert_eq!(a, b, "result must NOT depend on file read order");
    }

    #[test]
    fn lists_disjoint_and_alert_subset_of_never_retry() {
        let both: Vec<&&str> = RETRYABLE_EXIT_CODES
            .iter()
            .filter(|c| NEVER_RETRY_CODES.contains(c))
            .collect();
        assert!(both.is_empty(), "mã vừa retry vừa cấm retry: {both:?}");
        for c in ALERT_ON_STOP_CODES {
            assert!(is_never_retry(c), "có chuông nhưng không cấm retry: {c}");
            assert!(
                !is_retryable_exit_code(Some(c)),
                "có chuông mà lại retry: {c}"
            );
        }
        // Không mã nào xuất hiện hai lần trong cùng một danh sách (khai trùng = dễ mất dấu khi sửa).
        for list in [RETRYABLE_EXIT_CODES, NEVER_RETRY_CODES, ALERT_ON_STOP_CODES] {
            let mut sorted = list.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), list.len(), "list has duplicate codes");
        }
    }

    #[test]
    fn never_retry_dangerous_codes() {
        for c in [
            "UNKNOWN_TX_STATE",
            "BROADCAST_UNCERTAIN",
            "TX_REVERTED",
            "PENDING_TX_EXISTS",
            "DUPLICATE_INTENT",
            "BALANCE_MISMATCH",
            "CIRCUIT_BREAKER_INTEGRITY",
            "CIRCUIT_BREAKER",
            "INVENTORY_KEY_MISSING",
            "INSUFFICIENT_INVENTORY",
            "STORAGE_ERROR",
        ] {
            assert!(
                !is_retryable_exit_code(Some(c)),
                "{c} must NOT be retryable "
            );
            assert!(is_never_retry(c), "{c} must be declared never-retry ");
        }
        for c in [
            "UNKNOWN_TX_STATE",
            "TX_REVERTED",
            "INVENTORY_KEY_MISSING",
            "BROADCAST_UNCERTAIN",
            "STORAGE_ERROR",
        ] {
            assert!(is_alert_on_stop(c), "{c} must alert-on-stop ");
        }
        // `None` (không có mã) KHÔNG được coi là retry được.
        assert!(!is_retryable_exit_code(None));
        assert!(!is_retryable_exit_code(Some("MA_KHONG_TON_TAI")));
        assert_eq!(classify("MA_KHONG_TON_TAI"), CodeClass::Unclassified);
    }

    #[test]
    fn pipeline_codes_classified_correctly() {
        // Đại diện cho từng họ mã mà pipeline §128 sinh ra.
        assert_eq!(classify("STALE_QUOTE"), CodeClass::Retryable);
        assert_eq!(classify("GAS_STARVED"), CodeClass::Retryable);
        assert_eq!(classify("INVALID_INTENT"), CodeClass::NeverRetry);
        assert_eq!(classify("APPROVE_NOT_CONFIRMED"), CodeClass::NeverRetry);
        // `RECEIPT_NOT_FOUND` **KHÔNG** phải mã lỗi §108: nó là NHÃN trên `trace` bước 22 khi chưa thấy biên
        // lai (đúng như bản TS khai trong allowlist `exit.retry.test.ts:411`); kết cục của nhánh đó mới là mã
        // §108 — `UNKNOWN_TX_STATE` (INTEGRITY, cấm retry + rung chuông). Khai sai chỗ này = tạo "mã vùng mơ hồ".
        assert_eq!(classify("RECEIPT_NOT_FOUND"), CodeClass::Unclassified);
        assert!(non_error_literal_names().contains(&"RECEIPT_NOT_FOUND"));
        // Mã CHỈ CÓ Ở RUST: ký lỗi ⇒ chưa có gì ra chain ⇒ thử lại được (và KHÔNG rung chuông).
        assert_eq!(classify("SIGN_ERROR"), CodeClass::Retryable);
        assert!(!is_alert_on_stop("SIGN_ERROR"));
        assert_eq!(classify("NONCE_ERROR"), CodeClass::NeverRetry);
        assert!(is_alert_on_stop("NONCE_ERROR"));
        assert_eq!(classify("MISSING_SIGN_BROADCAST"), CodeClass::NeverRetry);
        // L12: mã của công tắc dừng — cấm retry (thử lại khi đang bị dừng là vô nghĩa) nhưng **KHÔNG**
        // rung chuông (người vận hành tự bấm công tắc, không phải sự cố của bot). Đảo một trong hai ⇒ ĐỎ.
        assert_eq!(classify("KILL_SWITCH"), CodeClass::NeverRetry);
        assert!(!is_retryable_exit_code(Some("KILL_SWITCH")));
        assert!(!is_alert_on_stop("KILL_SWITCH"));
        assert!(
            NON_ERROR_LITERALS.iter().all(|(_, why)| !why.is_empty()),
            "every allowlist entry must have a reason"
        );
    }
}
