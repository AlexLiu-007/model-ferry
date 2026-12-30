FROM rust:1.97-bookworm AS builder
WORKDIR /build
COPY . .
ARG CARGO_BUILD_JOBS=4
RUN cargo build --release --locked --jobs "${CARGO_BUILD_JOBS}" -p mf-admin --bins \
    && mkdir -p /out \
    && cp target/release/mf-admin target/release/mf-worker /out/

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --no-create-home mf
COPY --from=builder /out/ /usr/local/bin/
USER mf
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/mf-admin"]
