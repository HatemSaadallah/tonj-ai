FROM node:22-bookworm-slim AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1.93-bookworm AS backend-builder
WORKDIR /app
# Build dependencies against stub sources first so this layer is cached
# until Cargo.toml or Cargo.lock change.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release \
    && rm -rf src
COPY src ./src
# COPY keeps the files' original mtimes, which can be older than the stubs;
# touch them so cargo rebuilds the tonj crate itself.
RUN touch src/main.rs src/lib.rs && cargo build --release

FROM node:22-bookworm-slim AS frontend-dev
WORKDIR /app
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
EXPOSE 5173
CMD ["npm", "run", "dev"]

FROM rust:1.93-bookworm AS dev
RUN cargo install cargo-watch --version 8.5.2 --locked
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets
ENV RUST_LOG=info
EXPOSE 3000
CMD ["cargo", "watch", "-x", "run", "-w", "src", "-w", "Cargo.toml"]

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 -d /app -s /usr/sbin/nologin tonj
WORKDIR /app
COPY --from=backend-builder /app/target/release/tonj /app/tonj-app
COPY --from=frontend-builder /app/frontend/dist ./frontend/dist
COPY assets/ai_profiles ./assets/ai_profiles
ENV RUST_LOG=info
USER tonj
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3000/healthz || exit 1
CMD ["/app/tonj-app"]
