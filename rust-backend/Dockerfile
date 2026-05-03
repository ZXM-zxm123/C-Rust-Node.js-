FROM rust:1.76 AS builder

WORKDIR /build

COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release && rm -rf src

COPY src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y \
    libzmq3 \
    libsqlite3-0 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 1000 appuser

WORKDIR /app

COPY --from=builder /build/target/release/rust-backend /app/
COPY --from=builder /build/Cargo.toml /app/

RUN mkdir -p /data && chown -R appuser:appuser /app

USER appuser

EXPOSE 3000

CMD ["./rust-backend"]