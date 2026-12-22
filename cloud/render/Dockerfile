FROM node:22-slim AS web-builder

WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web ./
RUN npm run build

FROM rust:1.83-slim AS builder

WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY xtask ./xtask
RUN cargo build --release --manifest-path Cargo.toml -p api --bin api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/api /usr/local/bin/api
COPY --from=web-builder /web/dist /app/dashboard/dist

WORKDIR /app
COPY config ./config
ENV CLOUD_MODE=true
ENV PORT=10000
ENV MODE=PAPER
ENV EXECUTION_MODE=PAPER
ENV STRATEGY_VERSION=V4
ENV ATH_DIST_DIR=/app/dashboard/dist
ENV DATA_DIR=/app/data

EXPOSE 10000
CMD ["/usr/local/bin/api"]
