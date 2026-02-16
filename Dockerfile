FROM node:22-bookworm-slim AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1.93-bookworm AS backend-builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets
COPY --from=frontend-builder /app/frontend/dist ./frontend/dist
RUN cargo build --release

FROM node:22-bookworm-slim AS frontend-dev
WORKDIR /app
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
EXPOSE 5173
CMD ["sh", "-c", "npm install && npm run dev"]

FROM rust:1.93-bookworm AS dev
RUN cargo install cargo-watch
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets
ENV RUST_LOG=info
EXPOSE 3000
CMD ["cargo", "watch", "-x", "run", "-w", "src", "-w", "Cargo.toml"]

FROM debian:bookworm-slim
WORKDIR /app
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=backend-builder /app/target/release/tonj /app/tonj-app
COPY --from=backend-builder /app/frontend/dist ./frontend/dist
COPY --from=backend-builder /app/assets ./assets
COPY .env.example /app/.env.example
ENV RUST_LOG=info
EXPOSE 3000
CMD ["/app/tonj-app"]
