-- ATH BOT V3 — Supabase Postgres Schema
-- Chạy file này trong Supabase SQL Editor (Project -> SQL Editor -> New Query).

-- 1. Trạng thái bền vững của chiến lược V3 (tránh mất Trailing Peak / 2-SL Circuit Breaker khi Render restart)
CREATE TABLE IF NOT EXISTS public.v3_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  state_json JSONB NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. Sổ lệnh giao dịch (mirror bảng `trades` SQLite của bản local)
CREATE TABLE IF NOT EXISTS public.trades (
  trade_id          TEXT PRIMARY KEY,
  cycle_id          TEXT,
  intent_id         TEXT,
  tx_hash           TEXT,
  side              TEXT NOT NULL,
  at_ms             BIGINT NOT NULL,
  amount_in         TEXT,
  amount_out        TEXT,
  amount_in_symbol  TEXT,
  amount_out_symbol TEXT,
  fill_price_usd    DOUBLE PRECISION,
  value_usd         DOUBLE PRECISION,
  pool_fee_bps      DOUBLE PRECISION,
  gas_usd           DOUBLE PRECISION,
  realized_pnl_usd  DOUBLE PRECISION,
  mode              TEXT NOT NULL,
  note              TEXT
);

CREATE INDEX IF NOT EXISTS idx_trades_at_ms ON public.trades (at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_trades_cycle_id ON public.trades (cycle_id);

-- 3. Nhật ký sự kiện / cảnh báo bot
CREATE TABLE IF NOT EXISTS public.bot_events (
  id      BIGSERIAL PRIMARY KEY,
  at_ms   BIGINT NOT NULL,
  event   TEXT NOT NULL,
  payload JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE INDEX IF NOT EXISTS idx_bot_events_at_ms ON public.bot_events (at_ms DESC);

-- Bật Row Level Security (RLS) để chặn truy cập ẩn danh (anon); chỉ service_role (Render backend) mới được đọc/ghi.
ALTER TABLE public.v3_state ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.trades ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.bot_events ENABLE ROW LEVEL SECURITY;

-- ============================================================================
-- ATH BOT COMMERCIAL SERVICE LAYER (Multi-Tenant Licensing & Support)
-- ============================================================================

-- 4. Bản quyền khách hàng mua bot (Local Pro / Cloud Pro / Enterprise)
CREATE TABLE IF NOT EXISTS public.licenses (
  license_key     TEXT PRIMARY KEY,
  customer_email  TEXT,
  plan_tier       TEXT NOT NULL CHECK (plan_tier IN ('TRIAL', 'LOCAL_PRO', 'CLOUD_PRO', 'ENTERPRISE')),
  deployment_mode TEXT NOT NULL CHECK (deployment_mode IN ('LOCAL', 'CLOUD', 'HYBRID')),
  status          TEXT NOT NULL CHECK (status IN ('ACTIVE', 'SUSPENDED', 'EXPIRED')),
  max_bots        INTEGER NOT NULL DEFAULT 1,
  machine_id      TEXT,
  expires_at      TIMESTAMPTZ,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_licenses_status_expires ON public.licenses (status, expires_at);

-- 5. Theo dõi các phiên bản bot đang chạy của khách hàng (Cloud & Local heartbeat)
CREATE TABLE IF NOT EXISTS public.bot_instances (
  instance_id       TEXT PRIMARY KEY,
  license_key       TEXT REFERENCES public.licenses(license_key) ON DELETE CASCADE,
  name              TEXT NOT NULL,
  deployment_mode   TEXT NOT NULL CHECK (deployment_mode IN ('LOCAL', 'CLOUD')),
  network           TEXT NOT NULL,
  execution_mode    TEXT NOT NULL DEFAULT 'PAPER',
  last_heartbeat_ms BIGINT,
  status            TEXT NOT NULL DEFAULT 'IDLE',
  created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_bot_instances_license ON public.bot_instances (license_key);

-- 6. Phiếu hỗ trợ & gói chẩn đoán an toàn (0 secret) từ khách hàng
CREATE TABLE IF NOT EXISTS public.support_tickets (
  id               BIGSERIAL PRIMARY KEY,
  license_key      TEXT,
  category         TEXT NOT NULL,
  summary          TEXT NOT NULL,
  diagnostics_json JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE public.licenses ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.bot_instances ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.support_tickets ENABLE ROW LEVEL SECURITY;

-- ============================================================================
-- ATH BOT V4 — ADDITIVE SCHEMA (Multi-Pair State, 12-State Order FSM, Config, WFO)
-- ============================================================================

-- 7. Per-(network, pair) strategy & position state (replaces single-row v3_state bottleneck)
CREATE TABLE IF NOT EXISTS public.pair_states (
  network    TEXT NOT NULL,
  pair       TEXT NOT NULL,
  state_json JSONB NOT NULL,
  updated_ms BIGINT NOT NULL,
  PRIMARY KEY (network, pair)
);

-- 8. 12-state Order FSM with at most 1 active order per (network, pair)
CREATE TABLE IF NOT EXISTS public.orders (
  id                      TEXT PRIMARY KEY,
  client_order_id         TEXT UNIQUE NOT NULL,
  network                 TEXT NOT NULL,
  pair                    TEXT NOT NULL,
  side                    TEXT NOT NULL,
  status                  TEXT NOT NULL,
  amount_in               TEXT NOT NULL,
  min_amount_out          TEXT NOT NULL,
  amount_out              TEXT,
  tx_hash                 TEXT,
  fee_tier                INTEGER,
  nonce                   BIGINT,
  last_valid_block_height BIGINT,
  error_code              TEXT,
  error_message           TEXT,
  created_ms              BIGINT NOT NULL,
  updated_ms              BIGINT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_orders_active_per_pair
  ON public.orders (network, pair)
  WHERE status IN ('CREATED','QUOTED','APPROVED','SIGNED','BROADCAST','CONFIRMING','UNKNOWN');

CREATE INDEX IF NOT EXISTS idx_orders_pair_updated
  ON public.orders (network, pair, updated_ms DESC);

-- 9. Persisted hot-reloadable runtime config
CREATE TABLE IF NOT EXISTS public.runtime_config (
  key        TEXT PRIMARY KEY,
  value_json JSONB NOT NULL,
  updated_ms BIGINT NOT NULL
);

-- 10. Walk-Forward Optimization runs & DSR scorecards
CREATE TABLE IF NOT EXISTS public.wfo_runs (
  job_id      TEXT PRIMARY KEY,
  pair        TEXT NOT NULL,
  status      TEXT NOT NULL,
  params_json JSONB NOT NULL,
  result_json JSONB,
  error       TEXT,
  created_ms  BIGINT NOT NULL,
  updated_ms  BIGINT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_wfo_runs_created
  ON public.wfo_runs (created_ms DESC);

ALTER TABLE public.pair_states ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.runtime_config ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.wfo_runs ENABLE ROW LEVEL SECURITY;
