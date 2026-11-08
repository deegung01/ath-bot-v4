package ui

// guard.go — (D) pumpGuard: "máy ghi hình" cho luồng pump.
//
// Bối cảnh (notes_shell_responsive.md + notes_shell_responsive2.md): cả hai cửa sổ (chính + cài đặt)
// sống trên MỘT luồng pump; code blocking trong bất kỳ handler nào ⇒ Windows tuyên bố "Not Responding"
// sau ~5s. Các nguyên nhân đĩa/mạng đã rời pump (loader nền, probe nền, exec nền), nhưng nếu sau này
// còn sót/lọt một đường blocking nào thì phải BIẾT NGAY THỦ PHẠM là handler nào thay vì đoán.
//
// Cách hoạt động:
//   - Mỗi handler dễ blocking được bọc `guardRun("tên", fn)`: tên vào `App.guardHandler` lúc vào,
//     xoá lúc ra (atomic.Value — ghi từ pump, đọc từ goroutine guard).
//   - Goroutine `pumpGuardLoop` (start trong CreateWindow): mỗi 500ms PostMessage wmAppGuard tới cửa
//     sổ chính; wndProc trả lời bằng cách ghi `guardLastResp` (2 phép atomic — rẻ tuyệt đối).
//   - Im lặng > guardMaxSilence (1.5s = 3 nhịp probe) mà probe không được trả lời ⇒ pump chắc chắn
//     đang KẸT trong một handler ⇒ logToFile "PUMP BLOCKED trong handler <tên>" ĐÚNG MỘT lần cho mỗi
//     đợt kẹt; pump trả lời lại ⇒ reset, đợt kẹt sau được báo lại.
//
// Chống báo nhầm:
//   - guardArmed chỉ bật sau phản hồi ĐẦU TIÊN — giai đoạn CreateWindow trước message loop không bị
//     coi là "kẹt" dù probe đầu chưa ai trả lời.
//   - MessageBox/confirm mở modal loop riêng của Windows vẫn bơm message cho luồng ⇒ pump vẫn trả lời
//     probe trong lúc hộp thoại mở ⇒ không báo nhầm.
//   - a.ctx bị huỷ khi cửa sổ đóng ⇒ guard thoát, không còn goroutine bơm message vào HWND chết.

import (
	"fmt"
	"time"

	"athshell/internal/winapi"
)

const (
	guardProbeEvery = 500 * time.Millisecond  // nhịp gửi probe
	guardMaxSilence = 1500 * time.Millisecond // im lặng quá mức này ⇒ báo "PUMP BLOCKED" (3 nhịp probe)
	// guardAutoDumpMax: số lần TỰ ĐỘNG ghi logs/goroutines.txt cho mỗi phiên (chặn bão đĩa nếu kẹt lặp).
	guardAutoDumpMax = 3
)

// guardRun chạy một handler của pump ĐƯỢC THEO DÕI: ghi tên vào guardHandler lúc vào, xoá lúc ra.
// Chỉ gọi từ luồng pump (guardHandler được thiết kế ghi một luồng/đọc một luồng).
//
// P9-shell4: tên handler được ghi THÊM vào currentMsg.extra (diag.go) ⇒ log kẹt có đủ cả MESSAGE
// (mã + loại, vd WM_COMMAND) lẫn HANDLER (vd onSave(Lưu .env)) — trước đây chỉ có một trong hai.
func (a *App) guardRun(name string, fn func()) {
	a.guardHandler.Store(name)
	a.setCurrentExtra(name)
	start := time.Now()
	defer func() {
		a.setCurrentExtra("")
		a.guardHandler.Store("")
		// Handler chạy > 1 s: nhớ tên lại để dòng log của message BAO NGOÀI (ghi ở defer của wndProc,
		// lúc này guardRun đã trả về) vẫn nêu được tên handler — nếu không, log chỉ có mã message.
		if d := time.Since(start); d > slowMsgWarn {
			a.lastSlowHandler.Store(name)
		}
	}()
	fn()
}

// guardStep là MỘT nhịp quyết định của pumpGuard — hàm thuần để test không cần cửa sổ.
// Tham số: prevResp = guardLastResp của nhịp TRƯỚC; reported = đã báo cho đợt kẹt hiện tại chưa;
// lastResp = guardLastResp hiện tại; now = thời điểm nhịp này.
// Trả: (có báo?, prevResp mới, reported mới).
func guardStep(prevResp int64, reported bool, lastResp int64, now time.Time, maxSilence time.Duration) (say bool, newPrev int64, newReported bool) {
	if lastResp != prevResp {
		// Pump vừa trả lời (ít nhất một probe đã đi qua) ⇒ mở lại đợt theo dõi mới, xoá cờ báo.
		return false, lastResp, false
	}
	if reported {
		// Đã báo cho đợt kẹt này rồi — KHÔNG báo lại (đừng ngập log khi kẹt dài).
		return false, prevResp, true
	}
	if now.Sub(time.Unix(0, lastResp)) > maxSilence {
		return true, prevResp, true
	}
	return false, prevResp, reported
}

// guardBase trả mốc "phản hồi cuối" để ĐO khoảng im lặng: phản hồi thật nếu đã có, ngược lại là LÚC ARM.
//
// Vì sao cần (lỗi THẬT của bản shell4 đầu tiên, đã thấy trong dist-release/logs/shell.log 00:22:27):
// arm NGAY khi có hwnd ⇒ nhịp probe đầu tiên chạy TRƯỚC khi probe nào được trả lời ⇒ `guardLastResp` = 0
// ⇒ "im lặng" bị tính từ 01/01/1970 ⇒ log báo kẹt GIẢ với thời lượng vô lý ("497993h22m…"). Mốc đúng là
// thời điểm ARM: kẹt thật ngay từ đầu vẫn bị phát hiện (sau 1.5 s kể từ arm), mà không có báo giả.
func guardBase(lastResp, armedAt int64) int64 {
	if lastResp < armedAt {
		return armedAt
	}
	return lastResp
}

// pumpGuardLoop chạy ở GOROUTINE RIÊNG (start trong CreateWindow, thoát theo a.ctx): mỗi 500ms
// gửi probe wmAppGuard; probe không được trả lời quá guardMaxSilence ⇒ logToFile thủ phạm.
func (a *App) pumpGuardLoop() {
	prevResp := int64(0)
	reported := false
	for {
		select {
		case <-a.ctx.Done():
			return
		case <-time.After(guardProbeEvery):
		}
		if a.hwnd == 0 || !a.guardArmed.Load() {
			continue // chưa có cửa sổ (arm NGAY khi hwnd tồn tại — CreateWindow) ⇒ chưa đánh giá
		}
		lastResp := guardBase(a.guardLastResp.Load(), a.guardArmedAt.Load())
		var say bool
		say, prevResp, reported = guardStep(prevResp, reported, lastResp, time.Now(), guardMaxSilence)
		if say {
			name, _ := a.guardHandler.Load().(string)
			if name == "" {
				name = "(ngoài handler có guardRun — vd tạo control/DefWindowProc/modal)"
			}
			where := "(cửa sổ/message chưa ghi nhận)"
			if info, ok := a.currentMsgNow(); ok {
				where = fmt.Sprintf("message CUỐI nhận được: cửa sổ %s %s — bắt đầu %d ms trước (KHÔNG có nghĩa đây là thủ phạm: đọc stack goroutine 1 trong file chẩn đoán mới biết)",
					info.win, msgLabel(info), time.Since(info.at).Milliseconds())
			}
			// (P9-shell7) TÊN LỆNH Win32 đang chạy — dòng này là thứ bản shell5 THIẾU: với bằng chứng
			// 23:25:13 ta chỉ biết "message khác 4760 ms" + stack trong DispatchMessageW, không biết pump
			// đang ở DefWindowProcW (vòng lặp modal kéo cửa sổ) hay ở một lệnh chờ khác.
			if cname, cd, ok := a.currentWin32Call(); ok {
				where += fmt.Sprintf(" · LỆNH Win32 đang chạy: %s (%d ms)", cname, cd.Milliseconds())
			} else {
				where += " · LỆNH Win32 đang chạy: (không có — pump ở giữa hai lời gọi, xem stack)"
			}
			silence := time.Since(time.Unix(0, lastResp)).Round(time.Millisecond)
			a.logToFile(fmt.Sprintf("%s PUMP BLOCKED: %s; handler=%s. Probe wmAppGuard không được trả lời %v. Đọc file chẩn đoán (tự ghi ngay sau dòng này): stack goroutine 1 CÓ frame athshell/internal/ui.* = kẹt TRONG handler của vỏ; chỉ có syscall + ui.(*App).Run (GetMessageW/DispatchMessageW) = luồng pump ĐANG RẢNH mà Windows không giao message tới ⇒ lỗi HÀNG ĐỢI MESSAGE của môi trường, không phải code vỏ",
				time.Now().Format("2006-01-02 15:04:05.000"), where, name, silence))
			// TỰ ĐỘNG ghi chẩn đoán — bắt buộc, không phải tiện ích:
			// khi pump kẹt thì nút "Chẩn đoán" KHÔNG bấm được (chính pump không xử lý nổi message), mà
			// ARGX_SHELL_DIAG thì người dùng cuối không đặt. Đã gặp THẬT: vỏ kẹt trong GetMessageW, log chỉ
			// có dòng PUMP BLOCKED và KHÔNG có stacks ⇒ phải tự dump từ goroutine guard (nó vẫn sống).
			if n := a.autoDumps.Add(1); n <= guardAutoDumpMax {
				if path, err := a.dumpDiag(fmt.Sprintf("TỰ ĐỘNG: pump im lặng > %v (lần %d/%d)", guardMaxSilence, n, guardAutoDumpMax)); err == nil {
					a.logToFile(fmt.Sprintf("%s PUMP BLOCKED: đã tự ghi chẩn đoán (goroutine stacks + top-100 message chậm) ra %s", time.Now().Format("2006-01-02 15:04:05.000"), path))
				}
			}
		}
		winapi.PostMessageW.Call(a.hwnd, wmAppGuard, 0, 0)
	}
}

// mainCommandName đặt tên đọc được cho id WM_COMMAND của cửa sổ chính (phục vụ log PUMP BLOCKED).
func mainCommandName(id int) string {
	switch id {
	case idBtnDashboard:
		return "onOpenDashboard(Mở dashboard)"
	case idBtnStart:
		return "onStartBot(Chạy bot)"
	case idBtnStop:
		return "onStopBot(Dừng bot)"
	case idBtnRefresh:
		return "requestRefresh(Làm mới)"
	case idBtnSettings:
		return "openSettings(Cài đặt)"
	case idBtnExit:
		return "onExit(Thoát)"
	default:
		return fmt.Sprintf("id=%d", id)
	}
}

// settingsCommandName đặt tên đọc được cho id WM_COMMAND của cửa sổ cài đặt.
func settingsCommandName(id int) string {
	switch id {
	case idBtnSave:
		return "onSave(Lưu .env)"
	case idBtnDerive:
		return "onDerive(Suy địa chỉ)"
	case idBtnDeleteKey:
		return "onDeleteKey(Xoá khoá)"
	case idBtnCheck:
		return "onCheckWallet(Kiểm ví)"
	case idBtnLive:
		return "onEnableLive(Bật LIVE)"
	case idBtnAcl:
		return "onTightenAcl(icacls)"
	case idBtnDiag:
		return "onDiag(Chẩn đoán)"
	case idBtnClose:
		return "close(Đóng)"
	default:
		if id >= idShowBase && id < idShowBase+100 {
			return "onToggleShow(Hiện/Ẩn ô bí mật)"
		}
		if id >= idGenBase && id < idGenBase+100 {
			return "onGenerateToken(Tạo token)"
		}
		return fmt.Sprintf("id=%d", id)
	}
}
