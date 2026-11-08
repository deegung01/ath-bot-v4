package ui

import (
	"context"
	"net/http"
	"time"
)

// httpProbe kiểm tra một URL có trả 2xx hay không (dùng cho `GET /health` của dashboard —
// route này miễn token theo P8-1, nên vỏ KHÔNG cần và KHÔNG gửi token bao giờ).
//
// `ctx` cho phép HUÝ (khi cửa sổ đóng): bản cũ chỉ có Timeout của client — khi vỏ thoát, mọi
// probe đang treo vẫn phải đợi hết timeout mới nhả; nay NewRequestWithContext + client.Do cắt ngay.
func httpProbe(ctx context.Context, url string, timeout time.Duration) bool {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return false
	}
	client := &http.Client{Timeout: timeout}
	resp, err := client.Do(req)
	if err != nil {
		return false
	}
	defer resp.Body.Close()
	return resp.StatusCode >= 200 && resp.StatusCode < 300
}
