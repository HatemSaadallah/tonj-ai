FROM rust:1.88 as builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets

RUN cargo build --release

FROM rust:1.93-bookworm as dev
WORKDIR /app
RUN cargo install cargo-watch cargo-leptos
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY assets ./assets
ENV RUST_LOG=info
EXPOSE 3000
CMD ["cargo", "leptos", "watch"]

FROM debian:bookworm-slim
WORKDIR /app
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/tonj /app/tonj-app
COPY --from=builder /app/assets /app/assets
COPY .env.example /app/.env.example

ENV RUST_LOG=info
EXPOSE 3000
CMD ["/app/tonj-app"]
