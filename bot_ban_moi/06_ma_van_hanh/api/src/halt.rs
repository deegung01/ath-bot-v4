//! Tầng HTTP của **CÔNG TẮC DỪNG** (§L12/F.10) — "đường số 3" trong ba đường bật công tắc.
//!
//! Ba đường của spec (và đường nào thuộc về ai):
//!  1. `KILL_SWITCH=true` trong `.env` — **người vận hành sửa file**; API chỉ ĐỌC để báo cáo, và
//!     `POST /api/resume` **KHÔNG** gỡ được đường này (L12: *"the bot never un-halts itself"*);
//!  2. file `HALT` **HIỆN DIỆN** (`HALT_FILE`, mặc định `./data/HALT`) — dò LIVE ở cả pipeline lẫn
//!     runner, nên thả file là có hiệu lực NGAY, không cần restart;
//!  3. `POST /halt` có xác thực trên loopback — **CHÍNH LÀ file của (2)**: module này chỉ gọi
//!     [`engine::kill_switch::KillSwitch::engage_halt_file`]/`release_halt_file`, không tự nghĩ ra
//!     cơ chế dừng thứ hai. Nhờ vậy công tắc mà HTTP bật là công tắc mà lõi đọc — một nguồn sự thật.
//!
//! ## Luật token áp cho CẢ HAI tên (kể cả alias không có `/api/`)
//! `/api/halt` · `/api/resume` · `/halt` · `/resume` đều gọi [`require_token`] TRƯỚC khi đụng đĩa.
//! Alias `/halt` là tên trong spec, nhưng "đúng tên spec" không có nghĩa "miễn xác thực": một endpoint
//! dừng không xác thực cho phép bất kỳ tiến trình nào trên máy chặn bot ⇒ biến cơ chế an toàn thành vũ
//! khí (và `POST /halt` của oracle cũng nằm sau token). Test `ca_bon_route...` khoá điều này: thiếu/sai
//! token ⇒ 401 và **file HALT không được tạo**.
//!
//! ## Idempotent, và nói RÕ nó đã làm gì
//! `POST /api/halt` khi file đã tồn tại ⇒ 200 + `wroteFile=false` (bấm hai lần không phải lỗi);
//! `POST /api/resume` khi không có file ⇒ 200 + `removedFile=false`. Cả hai trả **trạng thái SAU khi
//! gọi** (`halted`, `label`, `stopReason`) để người gọi không phải đoán: khi `KILL_SWITCH=true` thì
//! `resume` nói ngay "đã xoá file nhưng VẪN ĐANG DỪNG vì `.env`".
//!
//! Khi GHI/XOÁ thất bại (đĩa chỉ-đọc, quyền, đường dẫn hỏng) ⇒ **500** `halt_write_failed` — không bao
//! giờ trả 200 cho một công tắc chưa thật sự bật (người vận hành tưởng bot đã dừng là kiểu sai nguy hiểm
//! nhất ở đúng chỗ này).

use axum::{extract::State, http::HeaderMap, response::Response};
use serde_json::json;

use crate::app::{blocking, ok_json, require_token, server_error, AppState};

/// `POST /api/halt` + `POST /halt`: GHI file HALT theo `HALT_FILE` của `.env`.
pub async fn halt_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let switch = state.kill_switch();
    // Ghi đĩa trong `spawn_blocking` (rajt định của crate: I/O chặn không chạy trong runtime tokio).
    match blocking("halt-engage", move || switch.engage_halt_file()).await {
        Ok(Ok(wrote)) => reply(&state, Action::Halt, wrote),
        Ok(Err(error)) => server_error(
            "halt_write_failed",
            format!("không GHI được file HALT ⇒ công tắc CHƯA bật, bot vẫn chạy: {error}"),
        ),
        Err(note) => server_error("halt_write_failed", note),
    }
}

/// `POST /api/resume` + `DELETE /api/halt` + `POST /resume`: XOÁ file HALT (đường (2)).
pub async fn resume_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let switch = state.kill_switch();
    match blocking("halt-release", move || switch.release_halt_file()).await {
        Ok(Ok(removed)) => reply(&state, Action::Resume, removed),
        Ok(Err(error)) => server_error(
            "halt_write_failed",
            format!("không XOÁ được file HALT ⇒ công tắc qua file VẪN bật: {error}"),
        ),
        Err(note) => server_error("halt_write_failed", note),
    }
}

/// Việc mà lượt gọi này vừa làm — quyết định câu `detail` (người vận hành đọc đúng cái đã xảy ra).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Halt,
    Resume,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Action::Halt => "halt",
            Action::Resume => "resume",
        }
    }

    /// Câu mô tả kết quả THẬT (đã làm / không có gì để làm + hệ quả).
    fn detail(self, changed: bool) -> &'static str {
        match (self, changed) {
            (Action::Halt, true) => {
                "đã GHI file HALT: từ chu kỳ kế tiếp MỌI quyết định giao dịch bị chặn (entry + mọi loại exit)"
            }
            (Action::Halt, false) => {
                "file HALT đã tồn tại — lần gọi này KHÔNG ghi lại (idempotent, bot vẫn đang dừng)"
            }
            (Action::Resume, true) => {
                "đã XOÁ file HALT: đường dừng qua file đã gỡ (nếu `.env` có KILL_SWITCH=true thì VẪN đang dừng)"
            }
            (Action::Resume, false) => {
                "không có file HALT để xoá (đã sạch từ trước) — trạng thái dừng qua `.env` không đổi"
            }
        }
    }
}

/// Dựng phản hồi: **đo LẠI** công tắc sau khi ghi/xoá rồi mới trả (không trả dự đoán).
fn reply(state: &AppState, action: Action, changed: bool) -> Response {
    let switch = state.kill_switch();
    let halted = switch.halted();
    let present = std::path::Path::new(&switch.halt_file).exists();
    let mut detail = action.detail(changed).to_string();
    // Đường `.env` là đường DUY NHẤT mà API này không gỡ được (L12) ⇒ nói thẳng, kèm việc phải làm.
    if action == Action::Resume && switch.env_on && halted {
        detail.push_str(
            " — LƯU Ý: `KILL_SWITCH=true` trong `.env` vẫn chặn (bot không tự gỡ đường `.env`): \
             sửa `.env` rồi khởi động lại",
        );
    }
    let stopped = switch.stop_reason().map(|reason| reason.as_str());
    ok_json(json!({
        "ok": true,
        "action": action.as_str(),
        "wroteFile": action == Action::Halt && changed,
        "removedFile": action == Action::Resume && changed,
        "killSwitch": switch.env_on,
        "halted": halted,
        "haltFile": switch.halt_file,
        "haltFilePresent": present,
        // `label`/`stopReason` lấy TRỰC TIẾP từ lõi (`KillSwitch::label`/`stop_reason`) — API không
        // tự đặt tên trạng thái riêng, để log của dashboard và log của bot dùng CÙNG một chuỗi.
        "label": switch.label(),
        "stopReason": stopped,
        "detail": detail,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{router, test_support::test_state};
    use axum::body::{to_bytes, Body};
    use axum::http::{Request as HttpRequest, StatusCode};
    use axum::Router;
    use serde_json::Value;
    use std::path::PathBuf;
    use tower::ServiceExt;

    /// Thư mục tạm riêng cho mỗi test (dọn trước khi dùng ⇒ không phụ thuộc lượt chạy trước).
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("argx-api4-halt-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// State MOCK có sẵn của crate + `HALT_FILE` TUYỆT ĐỐI trong thư mục tạm (test **không** được đụng
    /// `argx/data/` thật) và TTL cache DÀI (60 s) — nhờ vậy lượt `/api/status` thứ hai là cache HIT và
    /// test chứng minh được đúng thứ cần chứng minh: trường `halted` vẫn LIVE dù payload đã cache.
    fn state_with_halt(dir: &std::path::Path) -> AppState {
        let mut state = test_state();
        let mut env = (*state.env).clone();
        env.insert(
            "HALT_FILE".to_string(),
            dir.join("HALT").display().to_string(),
        );
        env.insert("DASHBOARD_CACHE_TTL_MS".to_string(), "60000".to_string());
        state.env = std::sync::Arc::new(env);
        state
    }

    async fn call(
        router: Router,
        method: &str,
        uri: &str,
        auth: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder().method(method).uri(uri);
        if let Some(value) = auth {
            builder = builder.header(axum::http::header::AUTHORIZATION, value);
        }
        let response = router
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    /// RĂNG CHÍNH của lượt này: `POST /api/halt` ⇒ có FILE THẬT trên đĩa + `/api/status` nói
    /// `halted=true`; `POST /api/resume` ⇒ file biến mất + `/api/status` nói `halted=false`.
    ///
    /// Đảo lại thành "chỉ đổi cờ trong RAM" hoặc bỏ `serve_cached_live` ở handler status ⇒ test này ĐỎ
    /// (lượt status thứ hai là cache HIT nên sẽ trả `halted=false` cũ).
    #[tokio::test]
    async fn halt_roi_status_thay_dung_roi_resume_thi_het_dung() {
        let dir = temp_dir("vong");
        let halt_path = dir.join("HALT");
        let state = state_with_halt(&dir);
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        // (1) Trước khi bấm công tắc: chạy bình thường, chưa có file.
        let (status, body) = call(app.clone(), "GET", "/api/status", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "status: {body}");
        assert_eq!(
            body["killSwitch"],
            json!(false),
            "KILL_SWITCH của .env test = false"
        );
        assert_eq!(body["halted"], json!(false));
        assert_eq!(body["haltFilePresent"], json!(false));
        assert_eq!(
            body["haltFile"].as_str(),
            Some(halt_path.display().to_string().as_str()),
            "`haltFile` phải là đường dẫn đã giải của HALT_FILE"
        );
        assert!(!halt_path.exists());

        // (2) POST /api/halt ⇒ GHI file THẬT (kiểm bằng fs, không tin phản hồi HTTP).
        let (status, body) = call(app.clone(), "POST", "/api/halt", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "halt: {body}");
        assert_eq!(body["ok"], json!(true));
        assert_eq!(body["wroteFile"], json!(true));
        assert_eq!(body["halted"], json!(true));
        assert_eq!(body["label"], json!("HALT"));
        assert_eq!(body["stopReason"], json!("halt"));
        assert!(
            halt_path.is_file(),
            "POST /api/halt phải tạo FILE HALT thật tại {}",
            halt_path.display()
        );

        // (3) /api/status (cache HIT — TTL 60 s) vẫn phải thấy `halted=true`.
        let (status, body) = call(app.clone(), "GET", "/api/status", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["halted"],
            json!(true),
            "`halted` là trạng thái LIVE, KHÔNG được cũ theo TTL cache: {body}"
        );
        assert_eq!(body["haltFilePresent"], json!(true));

        // (4) Bấm halt lần hai: idempotent, KHÔNG phải lỗi, KHÔNG ghi lại.
        let (status, body) = call(app.clone(), "POST", "/halt", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "alias /halt: {body}");
        assert_eq!(
            body["wroteFile"],
            json!(false),
            "file đã tồn tại ⇒ wroteFile=false"
        );
        assert_eq!(body["halted"], json!(true));

        // (5) POST /api/resume ⇒ XOÁ file thật.
        let (status, body) = call(app.clone(), "POST", "/api/resume", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "resume: {body}");
        assert_eq!(body["removedFile"], json!(true));
        assert_eq!(body["halted"], json!(false));
        assert_eq!(body["label"], json!("IDLE"));
        assert_eq!(body["stopReason"], Value::Null);
        assert!(
            !halt_path.exists(),
            "POST /api/resume phải XOÁ file {}",
            halt_path.display()
        );

        // (6) /api/status lại nói `halted=false`.
        let (status, body) = call(app.clone(), "GET", "/api/status", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["halted"], json!(false));
        assert_eq!(body["haltFilePresent"], json!(false));

        // (7) DELETE /api/halt cũng là đường XOÁ (khi không có file ⇒ 200, removedFile=false).
        let (status, body) = call(app.clone(), "DELETE", "/api/halt", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "DELETE /api/halt: {body}");
        assert_eq!(body["removedFile"], json!(false));
        assert_eq!(body["halted"], json!(false));

        // (8) và `POST /resume` (alias không có `/api/`) trả cùng luật.
        let (status, body) = call(app.clone(), "POST", "/resume", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "alias /resume: {body}");
        assert_eq!(body["ok"], json!(true));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RĂNG AN NINH: bốn route của công tắc đòi token như mọi route `/api/**` — và khi bị từ chối thì
    /// **KHÔNG được tạo file HALT** (một endpoint dừng hở = ai cũng chặn được bot).
    #[tokio::test]
    async fn ca_bon_route_cong_tac_deu_doi_token_va_khong_tao_file_khi_bi_tu_choi() {
        let dir = temp_dir("token");
        let halt_path = dir.join("HALT");
        let state = state_with_halt(&dir);
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        // Cả 5 tổ hợp (route, method) — kể cả hai alias đúng tên spec.
        let routes = [
            ("POST", "/api/halt"),
            ("DELETE", "/api/halt"),
            ("POST", "/api/resume"),
            ("POST", "/halt"),
            ("POST", "/resume"),
        ];
        for (method, route) in routes {
            let (status, body) = call(app.clone(), method, route, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "thiếu token: {method} {route}"
            );
            assert_eq!(body["error"].as_str(), Some("unauthorized"));

            let (status, _) = call(app.clone(), method, route, Some("Bearer sai-token")).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "sai token: {method} {route}"
            );

            let with_query = format!("{route}?token={}", state.token);
            let (status, _) = call(app.clone(), method, &with_query, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "token trong query phải bị bỏ qua: {method} {route}"
            );
            assert!(
                !halt_path.exists(),
                "bị TỪ CHỐI thì không được tạo file HALT ({method} {route})"
            );
        }

        // Đúng token ⇒ 200 (và lúc này file MỚI được tạo — bằng chứng việc kiểm token chạy TRƯỚC).
        let (status, body) = call(app.clone(), "POST", "/api/halt", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(halt_path.is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Đường `.env` KHÔNG gỡ được bằng HTTP (L12: *"the bot never un-halts itself"*): `resume` xoá file
    /// nhưng `halted` VẪN `true` + `stopReason='kill_switch'` + `detail` nói rõ việc phải làm.
    #[tokio::test]
    async fn resume_khong_go_duoc_duong_env_kill_switch() {
        let dir = temp_dir("env");
        let halt_path = dir.join("HALT");
        let mut state = state_with_halt(&dir);
        // Bật công tắc qua `.env` ĐÚNG như cấu hình thật: sửa TEXT rồi nạp qua `config` (strict).
        let text = crate::app::test_support::ENV_TEXT.replace(
            "MODE=PAPER",
            &format!(
                "MODE=PAPER\r\nKILL_SWITCH=true\r\nHALT_FILE={}",
                halt_path.display()
            ),
        );
        state.config = engine::config::load_from_env_text(&text).expect("cấu hình test hợp lệ");
        state.env = std::sync::Arc::new(engine::config::parse_env(&text));
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        let (status, body) = call(app.clone(), "POST", "/api/resume", Some(&bearer)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["removedFile"], json!(false), "không có file để xoá");
        assert_eq!(body["killSwitch"], json!(true));
        assert_eq!(
            body["halted"],
            json!(true),
            "KILL_SWITCH=true ⇒ vẫn dừng dù file đã bị xoá"
        );
        assert_eq!(body["stopReason"], json!("kill_switch"));
        assert_eq!(body["label"], json!("KILL_SWITCH"));
        assert!(
            body["detail"]
                .as_str()
                .unwrap_or_default()
                .contains("KILL_SWITCH=true"),
            "`detail` phải nói rõ đường `.env` vẫn chặn: {body}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
