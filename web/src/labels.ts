/** Nhãn tiếng Việt thân thiện cho các mã trạng thái kỹ thuật của backend. */

export function regimeShort(regime?: string | null): string {
  switch ((regime ?? '').toUpperCase()) {
    case 'TREND_UP':
      return 'Xu hướng tăng';
    case 'RANGE_MR':
      return 'Đi ngang';
    case 'VOL_EXPANSION':
      return 'Biến động mạnh';
    case 'BEAR_SHIELD':
      return 'Phòng thủ';
    default:
      return 'Đang theo dõi';
  }
}

export function regimeExplain(regime?: string | null): string {
  switch ((regime ?? '').toUpperCase()) {
    case 'TREND_UP':
      return 'Thị trường đang trong xu hướng tăng — bot chờ nhịp vào phù hợp.';
    case 'RANGE_MR':
      return 'Thị trường đi ngang — bot chỉ vào khi biên lợi nhuận đủ bù chi phí.';
    case 'VOL_EXPANSION':
      return 'Biến động tăng mạnh — bot tạm đứng ngoài để bảo toàn vốn.';
    case 'BEAR_SHIELD':
      return 'Thị trường yếu — bot đang giữ 100% tiền mặt (USDT) để bảo toàn vốn.';
    default:
      return 'Đang theo dõi tín hiệu thị trường.';
  }
}

export function poolStatusLabel(code?: string | null): string {
  switch ((code ?? '').toUpperCase()) {
    case 'QUOTE_ERROR':
      return 'Chưa lấy được báo giá';
    case 'NO_POOL':
      return 'Chưa tìm thấy pool';
    case 'ZERO_LIQUIDITY':
      return 'Thanh khoản quá thấp';
    default:
      return code ? 'Chưa sẵn sàng giao dịch' : 'Sẵn sàng';
  }
}

export function friendlyReason(code?: string | null, regime?: string | null): string {
  const raw = (code ?? '').trim();
  switch (raw.toUpperCase()) {
    case 'BEAR_SHIELD_ACTIVE':
    case 'CASH_SHIELD_BEAR':
    case 'BEAR_IMPULSE_BLOCKED':
    case 'MACRO_CASH_SHIELD_USDT':
      return 'Khiên tiền mặt đang bật — giữ 100% USDT, chưa mở vị thế mới.';
    case 'CASH_SHIELD_VOL_EXPANSION':
      return 'Biến động tăng mạnh — tạm đứng ngoài bảo toàn vốn.';
    case 'RANGE_MR_CHOP_GATE':
      return 'Thị trường đi ngang — đang chờ đủ điều kiện vào lệnh an toàn.';
    case 'WAIT_PULLBACK_GREEN':
      return 'Xu hướng tăng đã xác nhận — chờ nhịp hồi hợp lệ để vào lệnh.';
    case 'MIN_EDGE_BLOCKED':
      return 'Lợi nhuận dự kiến chưa đủ bù phí và trượt giá.';
    case 'GAS_SPIKE_GUARD':
      return 'Phí mạng đang cao — tạm chờ.';
    case 'CIRCUIT_BREAKER_LOCKED':
      return 'Cầu dao an toàn đang khoá — bảo vệ tài khoản.';
    case 'COOLDOWN_ACTIVE':
      return 'Đang trong thời gian nghỉ giữa các chu kỳ lệnh.';
    default:
      if (!raw) return regimeExplain(regime);
      if (/^[A-Z0-9_]+$/.test(raw)) return regimeExplain(regime);
      return raw;
  }
}

export function exitReasonLabel(reason?: string | null): string {
  const raw = (reason ?? '').trim();
  switch (raw.toUpperCase()) {
    case 'HARD_STOP_LOSS':
      return 'Cắt lỗ cứng';
    case 'TRAILING_STOP':
    case 'CHANDELIER_STOP':
    case 'TRAIL_STOP':
      return 'Chốt lời đuổi';
    case 'TAKE_PROFIT':
      return 'Chốt lời';
    case 'SIGNAL_EXIT':
      return 'Tín hiệu thoát';
    case 'TIME_STOP':
      return 'Hết thời gian giữ';
    case 'REGIME_EXIT':
      return 'Đổi trạng thái thị trường';
    case 'CIRCUIT_BREAKER':
      return 'Cầu dao an toàn';
    default:
      return raw && !/^[A-Z0-9_]+$/.test(raw) ? raw : 'Thoát lệnh';
  }
}

/** Lý do một chân rebalance của xoay vòng 1D (`crates/engine/src/v4_portfolio.rs` + `v4_rotation.rs`). */
export function rotationReasonLabel(reason?: string | null): string {
  const raw = (reason ?? '').trim().toUpperCase();
  switch (raw) {
    case 'SELECTED_TOP_K':
      return 'Thuộc nhóm dẫn đầu';
    case 'KEEP_HYSTERESIS_BUFFER':
      return 'Giữ theo vùng đệm';
    case 'OUT_OF_TOP_K':
      return 'Rời nhóm dẫn đầu';
    case 'SECTOR_CAP_REACHED':
      return 'Chạm trần nhóm';
    case 'PORTFOLIO_DD_LIMIT':
      return 'Vượt ngưỡng sụt giảm';
    case 'PROTECTIVE_EXIT':
      return 'Thoát phòng thủ';
    case 'CASH_SHIELD_BELOW_EMA50':
      return 'Giảm dưới đường trung bình 50 ngày';
    case 'STALE_DATA':
      return 'Dữ liệu cũ';
    case 'INVALID_VOLATILITY':
      return 'Biến động không hợp lệ';
    case 'BELOW_RS_THRESHOLD':
      return 'Đà tăng yếu hơn ngưỡng';
    default:
      return raw === '' ? '—' : raw;
  }
}
