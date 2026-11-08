// Package dashurl — dựng URL dashboard của ATH Bot từ `.env` (KHÔNG hardcode port/host).
//
// Luật L5 của dự án: dashboard CHỈ nghe loopback. Vỏ phần mềm không bao giờ được mở trình duyệt
// tới một host khác (kể cả khi `.env` bị sửa tay thành 0.0.0.0 / IP LAN) ⇒ mọi host không phải
// loopback bị TỪ CHỐI ngay ở đây, kèm lý do đọc được.
package dashurl

import (
	"fmt"
	"strconv"
	"strings"
)

const (
	DefaultHost = "127.0.0.1"
	DefaultPort = 8787
)

// Lookup là hàm tra biến môi trường (thường là `envfile.File.Get`).
type Lookup func(key string) (string, bool)

// IsLoopbackHost: host có nằm ĐÚNG trong bộ host mà server dashboard chịu bind — đồng bộ với
// `argx/src/dashboard/gate.ts` `ALLOWED_BIND = {127.0.0.1, ::1, localhost}`.
//
// N2 (lượt P8-4): trước đây dùng `net.IP.IsLoopback()` nên nhận CẢ dải 127.0.0.0/8. Hệ quả: `.env` đặt
// `DASHBOARD_HOST=127.0.0.2` thì vỏ mở trình duyệt tới host đó nhưng server TỪ CHỐI bind ⇒ người dùng
// chỉ thấy trang trắng. Nay siết cho KHỚP server: host lạ bị từ chối ngay ở vỏ, kèm lý do đọc được.
func IsLoopbackHost(host string) bool {
	h := strings.TrimSpace(strings.ToLower(host))
	if strings.HasPrefix(h, "[") && strings.HasSuffix(h, "]") {
		h = h[1 : len(h)-1]
	}
	return h == "127.0.0.1" || h == "::1" || h == "localhost"
}

// ParsePort đọc cổng 1..65535.
func ParsePort(raw string) (int, error) {
	port, err := strconv.Atoi(strings.TrimSpace(raw))
	if err != nil {
		return 0, fmt.Errorf("DASHBOARD_PORT %q không phải số nguyên", raw)
	}
	if port < 1 || port > 65535 {
		return 0, fmt.Errorf("DASHBOARD_PORT %d ngoài khoảng 1..65535", port)
	}
	return port, nil
}

// Base dựng `http://<host>:<port>` sau khi kiểm loopback + cổng.
func Base(host string, port int) (string, error) {
	if !IsLoopbackHost(host) {
		return "", fmt.Errorf("DASHBOARD_HOST %q KHÔNG phải loopback (L5: dashboard chỉ 127.0.0.1)", host)
	}
	if port < 1 || port > 65535 {
		return "", fmt.Errorf("DASHBOARD_PORT %d ngoài khoảng 1..65535", port)
	}
	h := strings.TrimSpace(host)
	if strings.Contains(h, ":") && !strings.HasPrefix(h, "[") {
		h = "[" + h + "]"
	}
	return fmt.Sprintf("http://%s:%d", h, port), nil
}

// FromEnv đọc DASHBOARD_HOST/DASHBOARD_PORT từ `.env`; thiếu thì dùng mặc định của dự án.
// Trả thêm một dòng ghi chú nếu đã dùng mặc định (để UI nói được "vì sao").
func FromEnv(get Lookup) (base string, port int, notes []string, err error) {
	host := DefaultHost
	if raw, ok := get("DASHBOARD_HOST"); ok && strings.TrimSpace(raw) != "" {
		host = strings.TrimSpace(raw)
	} else {
		notes = append(notes, fmt.Sprintf("DASHBOARD_HOST trống/thiếu trong .env ⇒ dùng mặc định %s", DefaultHost))
	}
	port = DefaultPort
	if raw, ok := get("DASHBOARD_PORT"); ok && strings.TrimSpace(raw) != "" {
		p, perr := ParsePort(raw)
		if perr != nil {
			return "", 0, notes, perr
		}
		port = p
	} else {
		notes = append(notes, fmt.Sprintf("DASHBOARD_PORT trống/thiếu trong .env ⇒ dùng mặc định %d", DefaultPort))
	}
	base, err = Base(host, port)
	if err != nil {
		return "", port, notes, err
	}
	return base, port, notes, nil
}

// Health trả URL kiểm tra sống/chết của dashboard (`GET /health` — miễn token theo P8-1).
func Health(base string) string {
	return strings.TrimRight(base, "/") + "/health"
}
