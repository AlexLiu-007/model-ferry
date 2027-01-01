# syntax=docker/dockerfile:1.7
FROM rust:1.97-bookworm AS builder
WORKDIR /build
COPY . .
ARG CARGO_BUILD_JOBS=4
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked --jobs "${CARGO_BUILD_JOBS}" -p gateway --bin mf-gateway \
    && mkdir -p /out \
    && cp target/release/mf-gateway /out/

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --no-create-home mf
COPY --from=builder /out/mf-gateway /usr/local/bin/mf-gateway
USER mf
EXPOSE 8090
ENTRYPOINT ["/usr/local/bin/mf-gateway"]
