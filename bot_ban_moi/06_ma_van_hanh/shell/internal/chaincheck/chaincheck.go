// Package chaincheck — hỏi `eth_getCode` để biết ví là EOA, hợp đồng hay uỷ nhiệm EIP-7702.
//
// Đây là cổng DUY NHẤT trong vỏ có chạm mạng, và nó chỉ gửi ĐỊA CHỈ CÔNG KHAI lên đúng RPC mà
// người dùng đã khai trong `.env`. TUYỆT ĐỐI không khoá riêng, không chữ ký, không tx.
package chaincheck

import (
	"bytes"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"time"
)

// Request là một lời gọi JSON-RPC chỉ-đọc.
type request struct {
	JSONRPC string        `json:"jsonrpc"`
	ID      int           `json:"id"`
	Method  string        `json:"method"`
	Params  []interface{} `json:"params"`
}

type response struct {
	Result string `json:"result"`
	Error  *struct {
		Code    int    `json:"code"`
		Message string `json:"message"`
	} `json:"error"`
}

// CodeAt gọi `eth_getCode(address, "latest")`. `timeout` chặn treo UI.
func CodeAt(rpcURL, address string, timeout time.Duration) (string, error) {
	if strings.TrimSpace(rpcURL) == "" {
		return "", fmt.Errorf("RPC_URL_PRIMARY trống — không kiểm được ví")
	}
	if timeout <= 0 {
		timeout = 6 * time.Second
	}
	body, err := json.Marshal(request{
		JSONRPC: "2.0",
		ID:      1,
		Method:  "eth_getCode",
		Params:  []interface{}{strings.TrimSpace(address), "latest"},
	})
	if err != nil {
		return "", err
	}
	client := &http.Client{Timeout: timeout}
	resp, err := client.Post(strings.TrimSpace(rpcURL), "application/json", bytes.NewReader(body))
	if err != nil {
		return "", fmt.Errorf("không gọi được RPC: %w", err)
	}
	defer resp.Body.Close()
	var out response
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		return "", fmt.Errorf("RPC trả về không đọc được (HTTP %d): %w", resp.StatusCode, err)
	}
	if out.Error != nil {
		return "", fmt.Errorf("RPC lỗi %d: %s", out.Error.Code, out.Error.Message)
	}
	if out.Result == "" {
		return "", fmt.Errorf("RPC không trả `result` cho eth_getCode (HTTP %d)", resp.StatusCode)
	}
	return out.Result, nil
}
