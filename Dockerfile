# Build from the repository root.
FROM docker.io/oven/bun:1.4.5-alpine AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package.json frontend/bun.lock ./
RUN bun install --frozen-lockfile
COPY frontend/ ./
COPY gcode_viewer/js/toolpath.js /app/gcode_viewer/js/
RUN bun run build

FROM docker.io/library/rust:1.100-trixie AS rust-builder
WORKDIR /app/rust
# Use the image toolchain. The development rust-toolchain.toml would fetch
# another channel and development components during the build.
COPY rust/Cargo.toml rust/Cargo.lock ./
COPY rust/.cargo/config.toml ./.cargo/config.toml
COPY rust/layercove-rs/Cargo.toml ./layercove-rs/
ARG CARGO_BUILD_JOBS
# Compile the locked dependencies against an empty crate, in a layer that
# survives source changes. Clean the placeholder so its newer timestamps
# cannot make Cargo treat the real sources as already built.
RUN mkdir layercove-rs/src \
    && echo 'fn main() {}' > layercove-rs/src/main.rs \
    && touch layercove-rs/src/lib.rs \
    && cargo build --locked --release --bin layercove-rs \
    && cargo clean --locked --release --package layercove-rs \
    && rm -r layercove-rs/src
COPY rust/layercove-rs/openapi.json ./layercove-rs/
COPY rust/layercove-rs/migrations/ ./layercove-rs/migrations/
COPY rust/layercove-rs/src/ ./layercove-rs/src/
RUN cargo build --locked --release --bin layercove-rs

FROM docker.io/library/debian:trixie-slim AS runtime
WORKDIR /app
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        ca-certificates curl ffmpeg gosu iproute2 libcap2-bin openssh-client openssl tzdata \
    && rm -rf /var/lib/apt/lists/*

# The optional Tailscale integration uses the CLI with the host's daemon.
RUN curl -fsSL https://pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg \
        -o /usr/share/keyrings/tailscale-archive-keyring.gpg \
    && curl -fsSL https://pkgs.tailscale.com/stable/debian/trixie.tailscale-keyring.list \
        -o /etc/apt/sources.list.d/tailscale.list \
    && apt-get update && apt-get install -y --no-install-recommends tailscale \
    && rm -rf /var/lib/apt/lists/*

# Keep legacy absolute paths in stored file records usable. Populate the
# volume once so Docker preserves its ownership across container upgrades.
RUN groupadd --gid 1000 layercove \
    && useradd --uid 1000 --gid 1000 --no-create-home --home-dir /data --shell /usr/sbin/nologin layercove \
    && install -d -o 1000 -g 1000 /data \
    && touch /data/.layercove \
    && ln -s /data /app/data

COPY --from=frontend-builder /app/static/ ./static/
COPY gcode_viewer/ ./gcode_viewer/
COPY --from=rust-builder /app/rust/target/release/layercove-rs ./layercove-rs
COPY deploy/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
COPY --chmod=755 deploy/layercove-probe.sh /usr/local/bin/layercove-probe
# Virtual printers can bind 322 and 990 after the entrypoint drops privileges.
RUN chmod +x /usr/local/bin/docker-entrypoint.sh \
    && setcap cap_net_bind_service=+ep /app/layercove-rs

ENV DATA_DIR=/data PORT=8000 LAYERCOVE_ROLE=all \
    STATIC_DIR=/app/static GCODE_VIEWER_DIR=/app/gcode_viewer \
    HOME=/data USER=layercove LOGNAME=layercove
USER 1000:1000
EXPOSE 322 990 3000 3002 6000 8000 8883 50000-50100
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
    CMD ["/usr/local/bin/layercove-probe", "health"]
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["/app/layercove-rs"]
