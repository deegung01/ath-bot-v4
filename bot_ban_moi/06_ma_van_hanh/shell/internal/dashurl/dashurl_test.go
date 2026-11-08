package dashurl

import "testing"

// TestIsLoopbackHost khoá bộ host ĐÚNG BẰNG bộ server dashboard chịu bind
// (`argx/src/dashboard/gate.ts` ALLOWED_BIND = 127.0.0.1 · ::1 · localhost). N2 (lượt P8-4): trước đây
// hàm này nhận cả dải 127.0.0.0/8 ⇒ vỏ mở URL tới `127.0.0.2` nhưng server TỪ CHỐI bind (trang trắng).
func TestIsLoopbackHost(t *testing.T) {
	yes := []string{"127.0.0.1", "::1", "localhost", "LOCALHOST", "[::1]"}
	no := []string{
		"", "0.0.0.0", "192.168.1.10", "10.0.0.5", "example.com", "8.8.8.8", "127.0.0.1.evil.com",
		// Cùng dải loopback nhưng server KHÔNG bind ⇒ phải bị từ chối (khớp server là điều kiện của N2).
		"127.0.0.2", "127.1.2.3", "::ffff:127.0.0.1",
	}
	for _, h := range yes {
		if !IsLoopbackHost(h) {
			t.Fatalf("%q phải là loopback", h)
		}
	}
	for _, h := range no {
		if IsLoopbackHost(h) {
			t.Fatalf("%q KHÔNG được coi là loopback (server sẽ từ chối bind)", h)
		}
	}
}

func TestBaseBuildsURL(t *testing.T) {
	got, err := Base("127.0.0.1", 8787)
	if err != nil {
		t.Fatal(err)
	}
	if got != "http://127.0.0.1:8787" {
		t.Fatalf("Base = %q", got)
	}
	v6, err := Base("::1", 8787)
	if err != nil {
		t.Fatal(err)
	}
	if v6 != "http://[::1]:8787" {
		t.Fatalf("Base IPv6 = %q", v6)
	}
}

func TestBaseRejectsNonLoopbackAndBadPort(t *testing.T) {
	if _, err := Base("0.0.0.0", 8787); err == nil {
		t.Fatal("0.0.0.0 phải bị TỪ CHỐI (L5: dashboard chỉ loopback)")
	}
	if _, err := Base("192.168.1.10", 8787); err == nil {
		t.Fatal("IP LAN phải bị TỪ CHỐI")
	}
	if _, err := Base("127.0.0.1", 0); err == nil {
		t.Fatal("cổng 0 phải bị TỪ CHỐI")
	}
	if _, err := Base("127.0.0.1", 70000); err == nil {
		t.Fatal("cổng > 65535 phải bị TỪ CHỐI")
	}
}

func TestFromEnvUsesFileValues(t *testing.T) {
	env := map[string]string{"DASHBOARD_HOST": "127.0.0.1", "DASHBOARD_PORT": "9091"}
	get := func(k string) (string, bool) { v, ok := env[k]; return v, ok }
	base, port, notes, err := FromEnv(get)
	if err != nil {
		t.Fatal(err)
	}
	if base != "http://127.0.0.1:9091" || port != 9091 {
		t.Fatalf("FromEnv = (%q, %d)", base, port)
	}
	if len(notes) != 0 {
		t.Fatalf("không nên có ghi chú khi .env khai đủ: %v", notes)
	}
	if Health(base) != "http://127.0.0.1:9091/health" {
		t.Fatalf("Health = %q", Health(base))
	}
}

func TestFromEnvDefaultsAndNotes(t *testing.T) {
	get := func(string) (string, bool) { return "", false }
	base, port, notes, err := FromEnv(get)
	if err != nil {
		t.Fatal(err)
	}
	if base != "http://127.0.0.1:8787" || port != DefaultPort {
		t.Fatalf("mặc định sai: (%q, %d)", base, port)
	}
	if len(notes) != 2 {
		t.Fatalf("phải có 2 ghi chú dùng mặc định, nhận %v", notes)
	}
}

func TestFromEnvRefusesHostileHostFromFile(t *testing.T) {
	env := map[string]string{"DASHBOARD_HOST": "0.0.0.0", "DASHBOARD_PORT": "8787"}
	get := func(k string) (string, bool) { v, ok := env[k]; return v, ok }
	if _, _, _, err := FromEnv(get); err == nil {
		t.Fatal("host 0.0.0.0 trong .env phải bị TỪ CHỐI thay vì mở trình duyệt ra ngoài")
	}
	env["DASHBOARD_HOST"], env["DASHBOARD_PORT"] = "127.0.0.1", "khong-phai-so"
	if _, _, _, err := FromEnv(get); err == nil {
		t.Fatal("port rác trong .env phải bị TỪ CHỐI")
	}
}
