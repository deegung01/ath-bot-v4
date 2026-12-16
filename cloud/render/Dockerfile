FROM rust:1.83-slim AS builder

WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

COPY bot_ban_moi ./bot_ban_moi
RUN cargo build --release --manifest-path bot_ban_moi/Cargo.toml --bin api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/bot_ban_moi/target/release/api /usr/local/bin/api
COPY --from=builder /app/bot_ban_moi/06_ma_van_hanh/api/dashboard/dist /app/dashboard/dist

WORKDIR /app
ENV CLOUD_MODE=true
ENV PORT=10000
ENV MODE=PAPER
ENV EXECUTION_MODE=PAPER
ENV STRATEGY_VERSION=V3
ENV ARGX_DIST_DIR=/app/dashboard/dist

EXPOSE 10000
CMD ["/usr/local/bin/api"]
