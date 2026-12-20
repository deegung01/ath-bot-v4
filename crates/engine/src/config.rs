//! Cấu hình runtime (§169) đọc từ file `.env` — **CHỈ ĐỌC**, không bao giờ ghi.
//!
//! Đối chiếu oracle TS (bản đóng băng làm mốc vi sai ở P9-5):
//! - `argx/src/config/schema.ts` — `MODE` là enum `DRY_RUN|PAPER|LIVE`, mặc định `DRY_RUN`, giá trị khác ⇒ reject.
//!   **Khác TS có chủ ý** (spec `.zcode/rotation-spec.md` §5.3): thiếu/rỗng `MODE` ⇒ `PAPER` (không phải
//!   `DRY_RUN`), và `LIVE` chỉ được xác nhận khi `LIVE_CONFIRM=CONFIRM_LIVE`. Giá trị tường minh vẫn được tôn trọng.
//! - `argx/src/dashboard/gate.ts` — 3 luật cứng của dashboard: (1) chỉ bind loopback,
//!   (2) token bắt buộc, (3) token chỉ nhận từ header `Authorization: Bearer`.
//!
//! Luật fail-closed: thiếu/sai cấu hình ⇒ **TỪ CHỐI chạy**, không có nhánh "cảnh báo rồi chạy".

use std::collections::BTreeMap;

use thiserror::Error;

/// Cổng mặc định của dashboard/API (§169).
pub const DEFAULT_DASHBOARD_PORT: u16 = 8787;

/// Host mặc định — loopback IPv4.
pub const LOOPBACK_IPV4: &str = "127.0.0.1";

/// Host ĐƯỢC PHÉP bind — giống HỆT `ALLOWED_BIND` của oracle (`argx/src/dashboard/gate.ts`).
/// `0.0.0.0`, IP LAN, hay tên miền ⇒ từ chối. Cố tình KHÔNG nới thành "cả dải 127.0.0.0/8"
/// để bản Rust và oracle không lệch nhau (P9-5 so vi sai).
pub const ALLOWED_BIND_HOSTS: [&str; 3] = [LOOPBACK_IPV4, "::1", "localhost"];

/// Scheme của header xác thực — tên cơ chế, không phải bí mật.
pub const AUTH_SCHEME: &str = "Bearer";

/// Lỗi cấu hình — mọi nhánh đều dừng tiến trình, không nhánh nào "đi tiếp cho xong".
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// `DASHBOARD_HOST` không phải loopback (L5).
    #[error(
        "DASHBOARD_HOST=\"{0}\" không phải loopback: API chỉ được bind 127.0.0.1/::1/localhost (L5). \
         Từ chối chạy thay vì phơi ra mạng."
    )]
    HostNotLoopback(String),
    /// `DASHBOARD_PORT` không phải số cổng hợp lệ.
    #[error("DASHBOARD_PORT=\"{0}\" không hợp lệ: cần số nguyên 1..=65535")]
    InvalidPort(String),
    /// Token rỗng ⇒ mọi route `/api/**` không thể xác thực ⇒ dừng (§L5/§107, giống `assertTokenConfigured`).
    #[error(
        "DASHBOARD_AUTH_TOKEN rỗng: mọi route /api/** đòi token (§L5/§107) nên API TỪ CHỐI khởi động."
    )]
    MissingToken,
    /// `MODE` ngoài enum §134.
    #[error("MODE=\"{0}\" không thuộc DRY_RUN|PAPER|LIVE (§134)")]
    UnknownMode(String),
    /// `KILL_SWITCH` ngoài `true`/`false` — luật cứng L12/§170: công tắc dừng không được ĐOÁN.
    /// Vì sao nằm ở đây (chứ không ở tầng đọc `.env` của `api`): một cấu hình mơ hồ ở công tắc dừng nghĩa là
    /// "bot chạy trong khi người vận hành tưởng nó đã dừng" ⇒ phải chặn ngay lúc KHỞI ĐỘNG, cùng chỗ với
    /// `MODE`/loopback/token. Ngữ nghĩa STRICT lấy từ oracle (`schema.ts:40`).
    #[error(
        "KILL_SWITCH=\"{0}\" không hợp lệ: chỉ nhận `true` hoặc `false` (thiếu khoá = false) — L12/§170"
    )]
    InvalidKillSwitch(String),
}

/// Khoá biến môi trường xác nhận LIVE rõ ràng (spec §5.3): LIVE chỉ có hiệu lực khi giá trị đúng
/// [`LIVE_CONFIRM_VALUE`] — thiếu/khoá khác ⇒ chưa xác nhận.
pub const LIVE_CONFIRM_ENV: &str = "LIVE_CONFIRM";
/// Giá trị duy nhất được coi là xác nhận LIVE.
pub const LIVE_CONFIRM_VALUE: &str = "CONFIRM_LIVE";

/// `MODE` (§134) — mirror `MODE = z.enum(['DRY_RUN','PAPER','LIVE'])`, nhưng **mặc định `PAPER`**
/// (spec §5.3: "Giữ cứng mặc định `MODE=PAPER` khi khởi động nếu không có biến môi trường xác nhận
/// Live rõ ràng" — khác oracle TS ở đúng điểm này, có chủ ý).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    DryRun,
    Paper,
    Live,
}

impl Mode {
    /// Đọc `MODE`; thiếu/rỗng ⇒ `PAPER` (không bao giờ mặc định sang LIVE hay DRY_RUN); giá trị lạ ⇒ lỗi.
    pub fn parse(raw: Option<&str>) -> Result<Self, ConfigError> {
        match raw.map(str::trim).filter(|s| !s.is_empty()) {
            None | Some("PAPER") => Ok(Mode::Paper),
            Some("DRY_RUN") => Ok(Mode::DryRun),
            Some("LIVE") => Ok(Mode::Live),
            Some(other) => Err(ConfigError::UnknownMode(other.to_string())),
        }
    }

    /// Chuỗi chính tắc (dùng cho log).
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::DryRun => "DRY_RUN",
            Mode::Paper => "PAPER",
            Mode::Live => "LIVE",
        }
    }
}

/// Mạng blockchain mà bot đang chạy (R4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Network {
    #[default]
    Arbitrum,
    Solana,
}

impl Network {
    /// Đọc cấu hình mạng từ NETWORK hoặc CHAIN_ID. Mặc định là Arbitrum.
    pub fn parse(raw_network: Option<&str>, raw_chain_id: Option<&str>) -> Self {
        if let Some(net) = raw_network.map(str::trim).filter(|s| !s.is_empty()) {
            if net.eq_ignore_ascii_case("solana") || net.eq_ignore_ascii_case("sol") {
                return Network::Solana;
            }
            if net.eq_ignore_ascii_case("arbitrum")
                || net.eq_ignore_ascii_case("arb")
                || net.eq_ignore_ascii_case("arbitrum one")
            {
                return Network::Arbitrum;
            }
        }
        if let Some(chain) = raw_chain_id.map(str::trim).filter(|s| !s.is_empty()) {
            if chain.eq_ignore_ascii_case("solana-mainnet")
                || chain == "101"
                || chain.eq_ignore_ascii_case("solana")
            {
                return Network::Solana;
            }
        }
        Network::Arbitrum
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Network::Arbitrum => "arbitrum",
            Network::Solana => "solana",
        }
    }

    pub fn chain_id(self) -> &'static str {
        match self {
            Network::Arbitrum => "42161",
            Network::Solana => "solana-mainnet",
        }
    }

    pub fn default_rpc(self) -> &'static str {
        match self {
            Network::Arbitrum => "https://arb1.arbitrum.io/rpc",
            Network::Solana => "https://api.mainnet-beta.solana.com",
        }
    }

    pub fn native_symbol(self) -> &'static str {
        match self {
            Network::Arbitrum => "ETH",
            Network::Solana => "SOL",
        }
    }

    pub fn native_decimals(self) -> u8 {
        match self {
            Network::Arbitrum => 18,
            Network::Solana => 9,
        }
    }

    pub fn is_solana(self) -> bool {
        matches!(self, Network::Solana)
    }

    pub fn is_arbitrum(self) -> bool {
        matches!(self, Network::Arbitrum)
    }
}

/// Cấu hình dashboard/API — `token` bất biến theo kiểu: **luôn khác rỗng** sau khi dựng xong.
#[derive(Clone, PartialEq, Eq)]
pub struct DashboardConfig {
    host: String,
    port: u16,
    token: String,
}

impl DashboardConfig {
    /// Host đã chuẩn hoá (`127.0.0.1` hoặc `::1`).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Cổng đã kiểm tra.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Token xác thực `/api/**` — dùng để so sánh, **KHÔNG được in/log**.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Địa chỉ dùng được cho cả `TcpListener::bind` lẫn URL (IPv6 bọc trong `[]`).
    pub fn bind_addr(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// `Debug` tự viết vì `#[derive(Debug)]` sẽ **in cả token** vào log/test-failure.
/// Bài học rò rỉ bí mật của P7: mật khẩu phải bị che ngay ở tầng kiểu dữ liệu, không trông vào kỷ luật người gọi.
impl std::fmt::Debug for DashboardConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let token_shape = format!("<redacted:{} char>", self.token.chars().count());
        f.debug_struct("DashboardConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("token", &token_shape)
            .finish()
    }
}

/// Cấu hình runtime đã kiểm tra xong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeConfig {
    /// `MODE` (§134).
    pub mode: Mode,
    /// Cấu hình dashboard/API (host loopback + cổng + token bắt buộc).
    pub dashboard: DashboardConfig,
    /// Cờ cho biết `PRIVATE_KEY` có giá trị hay không — **cố tình chỉ là `bool`**, giá trị khoá không rời khỏi đây.
    pub private_key_present: bool,
    /// `KILL_SWITCH` (§L12) — đường số 1 trong ba đường bật công tắc dừng (xem [`crate::kill_switch`]).
    /// Luật cứng: thiếu khoá ⇒ `false`; giá trị khác `true`/`false` ⇒ [`ConfigError::InvalidKillSwitch`].
    pub kill_switch: bool,
    /// Mạng blockchain hoạt động (Arbitrum hoặc Solana — R4).
    pub network: Network,
}

/// `MODE=LIVE` chỉ là TỰ ĐỀ NGHỊ; LIVE được **xác nhận** duy nhất khi `LIVE_CONFIRM` đúng bằng
/// [`LIVE_CONFIRM_VALUE`] (khoá thiếu/rỗng/lệch chữ ⇒ chưa xác nhận — fail-closed, spec §5.3).
pub fn live_confirmed(env: &BTreeMap<String, String>) -> bool {
    env.get(LIVE_CONFIRM_ENV)
        .map(|v| v.trim() == LIVE_CONFIRM_VALUE)
        .unwrap_or(false)
}

/// Tách `key=value` từ nội dung `.env`.
///
/// Luật (khớp `argx/.env` thật): bỏ dòng trống + dòng bắt đầu bằng `#`; cắt comment cuối dòng chỉ khi
/// có **dấu cách rồi `#`** (giữ nguyên `#` nằm giữa giá trị, ví dụ token có `#`); bỏ nháy bao ngoài;
/// `\r` của CRLF do [`str::lines`] xử lý.
pub fn parse_env(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        map.insert(key.to_string(), strip_value(value));
    }
    map
}

/// Cắt comment cuối dòng + nháy bao ngoài của một giá trị thô.
fn strip_value(raw: &str) -> String {
    let cut = match raw.find(" #") {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    let trimmed = cut.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 {
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return trimmed[1..trimmed.len() - 1].to_string();
        }
    }
    trimmed.to_string()
}

/// Chuẩn hoá host để so khớp allowlist: trim, hạ chữ thường, bỏ zone-id IPv6 (`fe80::1%eth0`).
fn normalize_host(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.find('%') {
        Some(idx) => lower[..idx].to_string(),
        None => lower,
    }
}

/// Host đã chuẩn hoá + đã xác nhận loopback, ở dạng literal để bind (`localhost` ⇒ `127.0.0.1`).
fn bind_host(raw: &str) -> Result<String, ConfigError> {
    let normalized = normalize_host(raw);
    match normalized.as_str() {
        "127.0.0.1" | "localhost" => Ok(LOOPBACK_IPV4.to_string()),
        "::1" => Ok("::1".to_string()),
        _ => Err(ConfigError::HostNotLoopback(raw.trim().to_string())),
    }
}

/// Cổng: thiếu ⇒ [`DEFAULT_DASHBOARD_PORT`]; không parse được hoặc `0` ⇒ lỗi.
fn parse_port(raw: Option<&str>) -> Result<u16, ConfigError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(DEFAULT_DASHBOARD_PORT),
        Some(text) => match text.parse::<u16>() {
            Ok(port) if port > 0 => Ok(port),
            _ => Err(ConfigError::InvalidPort(text.to_string())),
        },
    }
}

/// Dựng [`RuntimeConfig`] từ nội dung file `.env` — hàm THUẦN, không đọc đĩa (việc đọc do tầng gọi lo).
pub fn load_from_env_text(text: &str) -> Result<RuntimeConfig, ConfigError> {
    let map = parse_env(text);

    let mode = Mode::parse(map.get("MODE").map(String::as_str))?;
    let host = bind_host(
        map.get("DASHBOARD_HOST")
            .map(String::as_str)
            .unwrap_or(LOOPBACK_IPV4),
    )?;
    let port = parse_port(map.get("DASHBOARD_PORT").map(String::as_str))?;
    let token = map
        .get("DASHBOARD_AUTH_TOKEN")
        .map(|raw| raw.trim())
        .filter(|token| !token.is_empty())
        .ok_or(ConfigError::MissingToken)?
        .to_string();
    let private_key_present = map
        .get("PRIVATE_KEY")
        .is_some_and(|key| !key.trim().is_empty());
    // L12: công tắc dừng là LUẬT CỨNG ⇒ parse STRICT ngay ở đây (một nguồn sự thật: `kill_switch.rs`).
    let kill_switch = match crate::kill_switch::parse_kill_switch(
        map.get(crate::kill_switch::KILL_SWITCH_ENV)
            .map(String::as_str),
    ) {
        Ok(value) => value,
        Err(crate::kill_switch::KillSwitchError::InvalidBool(value)) => {
            return Err(ConfigError::InvalidKillSwitch(value))
        }
    };

    let network = Network::parse(
        map.get("NETWORK").map(String::as_str),
        map.get("CHAIN_ID").map(String::as_str),
    );

    Ok(RuntimeConfig {
        mode,
        dashboard: DashboardConfig { host, port, token },
        private_key_present,
        kill_switch,
        network,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.env` tối thiểu hợp lệ — dùng chung cho nhiều test (giống cấu trúc `argx/.env` thật: CRLF + comment cuối dòng).
    fn env_hop_le() -> String {
        [
            "# comment đầu file",
            "",
            "MODE=PAPER",
            "DASHBOARD_HOST=127.0.0.1          # loopback ONLY; any other value is rejected at startup (L5)",
            "DASHBOARD_PORT=8787",
            "DASHBOARD_AUTH_TOKEN=token-gia-lap-cho-test",
            "RPC_URL_PRIMARY=https://arb1.arbitrum.io/rpc",
            "PRIVATE_KEY=",
        ]
        .join("\r\n")
    }

    #[test]
    fn parse_env_bo_comment_va_dong_trong() {
        let map = parse_env(&env_hop_le());
        assert_eq!(map.get("MODE").map(String::as_str), Some("PAPER"));
        // Comment cuối dòng phải bị cắt (giá trị thật chỉ còn 127.0.0.1).
        assert_eq!(
            map.get("DASHBOARD_HOST").map(String::as_str),
            Some("127.0.0.1")
        );
        // URL có `//` và `:` vẫn nguyên vẹn.
        assert_eq!(
            map.get("RPC_URL_PRIMARY").map(String::as_str),
            Some("https://arb1.arbitrum.io/rpc")
        );
        // Khoá rỗng vẫn phải có mặt (để phân biệt "thiếu khoá" với "khoá rỗng").
        assert_eq!(map.get("PRIVATE_KEY").map(String::as_str), Some(""));
        assert!(!map.contains_key("# comment đầu file"));
    }

    #[test]
    fn parse_env_giu_dau_thang_trong_gia_tri_va_bo_nhay() {
        let map = parse_env("A=abc#def\nB=\"co nhay\"\nC='x'\nD=  khoang trang  \n");
        assert_eq!(map.get("A").map(String::as_str), Some("abc#def"));
        assert_eq!(map.get("B").map(String::as_str), Some("co nhay"));
        assert_eq!(map.get("C").map(String::as_str), Some("x"));
        assert_eq!(map.get("D").map(String::as_str), Some("khoang trang"));
    }

    #[test]
    fn host_khong_loopback_bi_tu_choi() {
        for host in [
            "0.0.0.0",
            "192.168.1.10",
            "10.0.0.5",
            "127.0.0.9", // loopback đúng nghĩa IP nhưng KHÔNG nằm allowlist của oracle ⇒ vẫn từ chối
            "example.com",
            "fe80::1%eth0",
            "",
        ] {
            let text = env_hop_le().replace("DASHBOARD_HOST=127.0.0.1", "")
                + &format!("\nDASHBOARD_HOST={host}\n");
            let err = load_from_env_text(&text).expect_err("host ngoài allowlist phải bị từ chối");
            assert!(
                matches!(err, ConfigError::HostNotLoopback(_)),
                "host {host:?} cho lỗi sai: {err:?}"
            );
        }
    }

    #[test]
    fn host_loopback_duoc_chuan_hoa_va_bind_addr_dung_dang() {
        // localhost (hoa) + khoảng trắng vẫn được chấp nhận và bind ra 127.0.0.1
        let text = env_hop_le().replace("DASHBOARD_HOST=127.0.0.1", "DASHBOARD_HOST=  LocalHost ");
        let cfg = load_from_env_text(&text).expect("localhost là loopback");
        assert_eq!(cfg.dashboard.host(), LOOPBACK_IPV4);
        assert_eq!(cfg.dashboard.bind_addr(), "127.0.0.1:8787");

        // ::1 ⇒ bọc trong [] để dùng được cho cả SocketAddr lẫn URL
        let text = env_hop_le().replace("DASHBOARD_HOST=127.0.0.1", "DASHBOARD_HOST=::1");
        let cfg = load_from_env_text(&text).expect("::1 là loopback");
        assert_eq!(cfg.dashboard.host(), "::1");
        assert_eq!(cfg.dashboard.bind_addr(), "[::1]:8787");
    }

    #[test]
    fn port_mac_dinh_8787_va_port_sai_bi_tu_choi() {
        let thieu_port = env_hop_le().replace("DASHBOARD_PORT=8787", "");
        assert_eq!(
            load_from_env_text(&thieu_port).unwrap().dashboard.port(),
            DEFAULT_DASHBOARD_PORT
        );

        for bad in ["0", "70000", "abc", "-1", "8787.5"] {
            let text =
                env_hop_le().replace("DASHBOARD_PORT=8787", &format!("DASHBOARD_PORT={bad}"));
            let err = load_from_env_text(&text).expect_err("cổng sai phải bị từ chối");
            assert!(
                matches!(err, ConfigError::InvalidPort(_)),
                "cổng {bad:?} cho lỗi sai: {err:?}"
            );
        }
    }

    #[test]
    fn token_rong_thi_tu_choi_du_mode_nao() {
        // Token rỗng: lỗi kể cả DRY_RUN (giống `assertTokenConfigured` của oracle — token là điều kiện của
        // route /api/**, không phụ thuộc MODE).
        for mode in ["DRY_RUN", "PAPER", "LIVE"] {
            let text = env_hop_le()
                .replace("MODE=PAPER", &format!("MODE={mode}"))
                .replace(
                    "DASHBOARD_AUTH_TOKEN=token-gia-lap-cho-test",
                    "DASHBOARD_AUTH_TOKEN=      # required whenever MODE != DRY_RUN",
                );
            assert_eq!(
                load_from_env_text(&text).unwrap_err(),
                ConfigError::MissingToken,
                "MODE={mode} mà token rỗng phải TỪ CHỐI"
            );
        }
        // và khi có token thì qua
        assert!(!load_from_env_text(&env_hop_le())
            .unwrap()
            .dashboard
            .token()
            .is_empty());
    }

    /// Spec §5.3: thiếu/rỗng `MODE` ⇒ `PAPER` (KHÔNG phải `DRY_RUN` như oracle, và không bao giờ là LIVE);
    /// giá trị tường minh vẫn được tôn trọng; giá trị lạ ⇒ từ chối.
    #[test]
    fn mode_mac_dinh_paper_va_gia_tri_la_bi_tu_choi() {
        let thieu_mode = env_hop_le().replace("MODE=PAPER", "");
        assert_eq!(
            load_from_env_text(&thieu_mode).unwrap().mode,
            Mode::Paper,
            "thiếu MODE ⇒ PAPER"
        );
        let mode_trong = env_hop_le().replace("MODE=PAPER", "MODE=   ");
        assert_eq!(
            load_from_env_text(&mode_trong).unwrap().mode,
            Mode::Paper,
            "MODE rỗng ⇒ PAPER"
        );
        assert_eq!(
            load_from_env_text(&env_hop_le().replace("MODE=PAPER", "MODE=paper")).unwrap_err(),
            ConfigError::UnknownMode("paper".to_string())
        );
        assert_eq!(
            load_from_env_text(&env_hop_le().replace("MODE=PAPER", "MODE=DRY_RUN"))
                .unwrap()
                .mode,
            Mode::DryRun,
            "MODE=DRY_RUN tường minh vẫn được tôn trọng"
        );
        assert_eq!(
            load_from_env_text(&env_hop_le().replace("MODE=PAPER", "MODE=LIVE"))
                .unwrap()
                .mode,
            Mode::Live
        );
        assert_eq!(Mode::DryRun.as_str(), "DRY_RUN");
        assert_eq!(Mode::Paper.as_str(), "PAPER");
        assert_eq!(Mode::Live.as_str(), "LIVE");
    }

    /// Spec §5.3: LIVE chỉ được XÁC NHẬN khi `LIVE_CONFIRM` đúng bằng `CONFIRM_LIVE`.
    #[test]
    fn live_chi_xac_nhan_khi_live_confirm_dung_chuoi() {
        let map = |text: &str| parse_env(text);
        assert!(
            !live_confirmed(&map("")),
            "thiếu LIVE_CONFIRM ⇒ chưa xác nhận LIVE"
        );
        for bad in [
            "LIVE_CONFIRM=",
            "LIVE_CONFIRM=yes",
            "LIVE_CONFIRM=confirm_live",
            "LIVE_CONFIRM=CONFIRM_LIVEX",
            "EXECUTION_MODE=LIVE",
            "MODE=LIVE",
        ] {
            assert!(!live_confirmed(&map(bad)), "{bad:?} không được coi là xác nhận LIVE");
        }
        assert!(live_confirmed(&map("LIVE_CONFIRM=CONFIRM_LIVE")));
        assert!(live_confirmed(&map("LIVE_CONFIRM=  CONFIRM_LIVE  ")));
    }

    /// L12/§170: `KILL_SWITCH` là LUẬT CỨNG — thiếu khoá ⇒ `false` (chạy), `true`/`false` ⇒ đọc được,
    /// giá trị khác ⇒ **TỪ CHỐI KHỞI ĐỘNG** (không đoán ý người vận hành ở đúng chỗ này).
    #[test]
    fn kill_switch_la_luat_cung_thieu_thi_false_gia_tri_la_thi_tu_choi() {
        assert!(
            !load_from_env_text(&env_hop_le()).unwrap().kill_switch,
            "thiếu KILL_SWITCH ⇒ false (mặc định an toàn của oracle)"
        );
        let on = env_hop_le() + "\nKILL_SWITCH=true\n";
        assert!(load_from_env_text(&on).unwrap().kill_switch);
        let off = env_hop_le() + "\nKILL_SWITCH=false\n";
        assert!(!load_from_env_text(&off).unwrap().kill_switch);

        for bad in ["TRUE", "1", "yes", "true,false"] {
            let text = env_hop_le() + &format!("\nKILL_SWITCH={bad}\n");
            assert_eq!(
                load_from_env_text(&text).unwrap_err(),
                ConfigError::InvalidKillSwitch(bad.to_string()),
                "{bad:?} phải bị TỪ CHỐI"
            );
        }
    }

    #[test]
    fn private_key_chi_lo_ra_dang_bool() {
        assert!(
            !load_from_env_text(&env_hop_le())
                .unwrap()
                .private_key_present
        );
        let co_khoa = env_hop_le().replace("PRIVATE_KEY=", "PRIVATE_KEY=0xdeadbeef-khoa-gia-lap");
        let cfg = load_from_env_text(&co_khoa).expect("khoá có giá trị không làm cấu hình lỗi");
        assert!(cfg.private_key_present);
        // Bí mật KHÔNG được xuất hiện trong Debug của cấu hình (chống rò rỉ qua log/panic message).
        let shown = format!("{cfg:?}");
        assert!(!shown.contains("0xdeadbeef"), "Debug rò khoá: {shown}");
        let shown_dash = format!("{:?}", cfg.dashboard);
        assert!(
            !shown_dash.contains(cfg.dashboard.token()),
            "Debug rò token: {shown_dash}"
        );
        assert!(shown_dash.contains("redacted"));
    }

    #[test]
    #[ignore = "requires legacy argx/.env fixture (not present in V5 workspace)"]
    fn doc_duoc_env_that_cua_oracle() {
        // Đọc THẬT `argx/.env` (CHỈ ĐỌC) — parser phải nuốt được file thật, kể cả CRLF + comment cuối dòng.
        // Test này KHÔNG khoá giá trị (token/port có thể đổi) mà khoá BẤT BIẾN: cấu trúc đúng + nhất quán
        // với luật fail-closed. P9-0 đã phát hiện `DASHBOARD_AUTH_TOKEN` đang TRỐNG (xem notes_P9-0.md §8).
        // V5 workspace không còn thư mục legacy argx/; bỏ qua khi fixture vắng mặt.
        let Ok(text) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env")) else {
            eprintln!("skip doc_duoc_env_that_cua_oracle: legacy argx/.env fixture not present");
            return;
        };
        let map = parse_env(&text);
        assert_eq!(
            map.get("DASHBOARD_HOST").map(String::as_str),
            Some("127.0.0.1")
        );
        assert!(
            map.get("DASHBOARD_PORT")
                .and_then(|p| p.parse::<u16>().ok())
                .is_some(),
            "DASHBOARD_PORT trong argx/.env phải là số cổng hợp lệ"
        );
        assert!(
            matches!(
                map.get("MODE").and_then(|m| Mode::parse(Some(m)).ok()),
                Some(Mode::DryRun | Mode::Paper | Mode::Live)
            ),
            "MODE trong argx/.env phải thuộc DRY_RUN|PAPER|LIVE (§134)"
        );
        // Luật cứng P9-0: KHÔNG ký, KHÔNG ví ⇒ khoá phải vẫn TRỐNG.
        assert_eq!(
            map.get("PRIVATE_KEY").map(String::as_str),
            Some(""),
            "PRIVATE_KEY trong argx/.env phải TRỐNG ở P9-0"
        );
        // Nạp cấu hình phải NHẤT QUÁN với việc có/không token (thiếu token ⇒ MissingToken).
        let has_token = map
            .get("DASHBOARD_AUTH_TOKEN")
            .is_some_and(|t| !t.trim().is_empty());
        match load_from_env_text(&text) {
            Ok(cfg) => assert!(has_token && !cfg.dashboard.token().is_empty()),
            Err(ConfigError::MissingToken) => {
                assert!(!has_token, "có token mà vẫn báo thiếu token")
            }
            Err(other) => panic!("argx/.env không được lỗi kiểu khác: {other:?}"),
        }
    }

    #[test]
    fn test_network_parse_va_cac_thuoc_tinh() {
        assert_eq!(Network::parse(Some("arbitrum"), None), Network::Arbitrum);
        assert_eq!(Network::parse(Some("ARB"), None), Network::Arbitrum);
        // Vỏ launcher ghi NETWORK theo hợp đồng PROJECT.md ("Arbitrum One"/"Solana"). Nếu parser
        // không nhận "Arbitrum One", lựa chọn mạng bị bỏ qua và CHAIN_ID cũ sẽ quyết định mạng
        // (vd: CHAIN_ID="solana-mainnet" còn lại ⇒ chạy nhầm Solana dù người dùng chọn Arbitrum).
        assert_eq!(Network::parse(Some("Arbitrum One"), None), Network::Arbitrum);
        assert_eq!(Network::parse(Some("ARBITRUM ONE"), None), Network::Arbitrum);
        assert_eq!(
            Network::parse(Some("Arbitrum One"), Some("solana-mainnet")),
            Network::Arbitrum
        );
        assert_eq!(Network::parse(Some("Solana"), Some("42161")), Network::Solana);
        assert_eq!(Network::parse(Some("solana"), None), Network::Solana);
        assert_eq!(Network::parse(Some("SOL"), None), Network::Solana);
        assert_eq!(Network::parse(None, Some("solana-mainnet")), Network::Solana);
        assert_eq!(Network::parse(None, Some("101")), Network::Solana);
        assert_eq!(Network::parse(None, Some("42161")), Network::Arbitrum);
        assert_eq!(Network::parse(None, None), Network::Arbitrum);

        let sol = Network::Solana;
        assert_eq!(sol.as_str(), "solana");
        assert_eq!(sol.chain_id(), "solana-mainnet");
        assert_eq!(sol.default_rpc(), "https://api.mainnet-beta.solana.com");
        assert_eq!(sol.native_symbol(), "SOL");
        assert_eq!(sol.native_decimals(), 9);

        let arb = Network::Arbitrum;
        assert_eq!(arb.as_str(), "arbitrum");
        assert_eq!(arb.chain_id(), "42161");
        assert_eq!(arb.default_rpc(), "https://arb1.arbitrum.io/rpc");
        assert_eq!(arb.native_symbol(), "ETH");
        assert_eq!(arb.native_decimals(), 18);
    }
}

