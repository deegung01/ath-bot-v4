# DISPATCH — Forensic Auditor (Integrity Forensics & Anti-Cheating Auditor)

## Mission
Thực hiện kiểm tra pháp y toàn vẹn (Forensic Integrity Audit) theo quy trình chuẩn mực:
Xác minh tính chân thực (authenticity) tuyệt đối của các sản phẩm bàn giao, bảo đảm không có mã giả (dummy/facade), không hardcode kết quả kiểm thử, không che giấu lỗi, và tuân thủ 100% chính sách không file .bat (Zero .bat Policy).

## Scope & Inputs
- User Request: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md (BẮT BUỘC ĐỌC)
- Project Master Spec: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Release Directory: C:\Users\Admin\Documents\local bot trade\release\ATH-Bot/
- Release Zip: C:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip
- Worker 2 Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\handoff.md
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1

## Forensic Audit Checks
1. **Zero .bat Policy Forensic Check**:
   - Quét toàn bộ repository, thư mục `release/ATH-Bot/`, và bên trong `ATH-Bot-v1.0.0-windows-x64.zip`.
   - Xác nhận không có bất kỳ file nào có phần mở rộng `.bat` hoặc `.cmd`.
   - Xác minh file `CHAY_ATH_BOT.bat` và `MO_GIAO_DIEN_DASHBOARD.bat` đã bị xóa hoàn toàn khỏi đĩa.
2. **Authentic Binary Compilation Check**:
   - Kiểm tra `release/ATH-Bot/ATH-Bot.exe`: xác nhận là tệp thực thi PE 64-bit hợp lệ (kích thước ~8.3MB), được biên dịch từ Go (`athshell/cmd/ath-shell`), có embedded icon và VersionInfo 1.0.0.0, không phải dummy script hay file rỗng.
   - Kiểm tra `release/ATH-Bot/ath_bot.exe`: xác nhận là tệp PE 64-bit hợp lệ (~14.5MB), khớp với `bot_ban_moi/target/release/api.exe`, được biên dịch từ Rust release profile.
3. **Dashboard Artifact Authenticity Check**:
   - Kiểm tra `release/ATH-Bot/dashboard/dist/`: xác nhận chứa bản build production của React 19 (HTML, JS, CSS, assets), không phải placeholder.
4. **Standalone Packaging Authenticity Check**:
   - Kiểm tra `release/ATH-Bot-v1.0.0-windows-x64.zip`: kiểm tra CRC32 của các file trong zip, bảo đảm zip được tạo hợp lệ, có thể giải nén trơn tru và kích thước ~11.3MB.
5. **No Cheating / Hardcoding Check**:
   - Rà soát mã nguồn Go launcher và Rust backend, bảo đảm không có logic gian lận, bypass kiểm tra, hay hardcode response giả mạo.

## Audit Verdict
- Phán quyết bắt buộc: **CLEAN** hoặc **INTEGRITY VIOLATION**.
- Lưu ý quy tắc: Nếu phát hiện bất kỳ dấu hiệu gian lận nào, phán quyết là `INTEGRITY VIOLATION` (quyền phủ quyết nhị phân - binary veto). Nếu toàn bộ kiểm tra đều trung thực và đạt chuẩn, phán quyết là `CLEAN`.

## Output Requirements
Viết báo cáo vào: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1\handoff.md`. Khi xong, gửi thông điệp thông báo cho Orchestrator.


## 2026-11-07T15:19:10Z
[Message from ed746d6d-d4de-4c9e-b06c-d6da0c166eb9]
You are the Forensic Integrity Auditor (auditor_com_1).
Your working directory is: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1\
You MUST read:
- ORIGINAL_REQUEST.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- DISPATCH.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1\DISPATCH.md
- PROJECT.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Worker 2 Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\handoff.md

Your forensic audit tasks:
1. Zero .bat Policy Forensic Check:
   - Scan entire repository, release/ATH-Bot/, and inside the zip archive.
   - Confirm ZERO .bat or .cmd files exist. Confirm CHAY_ATH_BOT.bat and MO_GIAO_DIEN_DASHBOARD.bat are completely deleted.
2. Authentic Binary Compilation Check:
   - Verify release/ATH-Bot/ATH-Bot.exe is a genuine 64-bit PE executable (~8.3MB) compiled from Go with embedded icon and VersionInfo 1.0.0.0.
   - Verify release/ATH-Bot/ath_bot.exe is a genuine 64-bit PE executable (~14.5MB) compiled from Rust release profile.
3. Dashboard Artifact Authenticity Check:
   - Verify release/ATH-Bot/dashboard/dist/ contains genuine production React 19 bundle assets (Lightweight charts, JS, CSS, HTML).
4. Standalone Packaging Authenticity Check:
   - Verify release/ATH-Bot-v1.0.0-windows-x64.zip integrity, central directory, CRC32 checks, uncompressed size (~23.5MB).
5. Anti-Cheating & No-Hardcoding Check:
   - Verify there are no mock servers, no dummy implementations, no hardcoded verification strings or bypasses.

Deliver your binary verdict: CLEAN or INTEGRITY VIOLATION.
Write your complete audit report to: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1\handoff.md`.
When done, notify orchestrator via send_message.


## 2026-11-07T15:37:42Z
[Message from ed746d6d-d4de-4c9e-b06c-d6da0c166eb9]
**Context**: Status check on forensic integrity audit
**Content**: Orchestrator checking in on your audit progress. Please report current status and ETA for handoff.md.
**Action**: Update your progress.md and finish your handoff.md report.
