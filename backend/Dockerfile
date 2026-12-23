FROM rust:1.97-bookworm AS builder
WORKDIR /build
COPY . .
RUN cargo build --release --locked -p mf-admin

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --no-create-home mf
COPY --from=builder /build/target/release/mf-admin /usr/local/bin/mf-admin
USER mf
EXPOSE 8080
ENTRYPOINT ["mf-admin"]
