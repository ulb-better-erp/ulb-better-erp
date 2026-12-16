# syntax=mirror.gcr.io/docker/dockerfile:1
# Image of ULB-BETTER-ERP: one static binary on `scratch` (okf/ops/docker.md).
# Base images are pinned by digest through Renovate (docker:pinDigests).

FROM mirror.gcr.io/library/node:24-alpine AS client
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY tsconfig.json vite.config.ts ./
COPY resources ./resources
COPY public ./public
RUN npm run build

FROM mirror.gcr.io/library/alpine:3.23 AS tzdata
# Always the newest zone data; the base image is pinned by digest through Renovate.
# hadolint ignore=DL3018
RUN apk add --no-cache tzdata

# The official image already has gcc, musl-dev and ca-certificates.
FROM mirror.gcr.io/library/rust:1.99-alpine AS server
SHELL ["/bin/ash", "-eo", "pipefail", "-c"]
# cargo-auditable embeds the dependency list in the binary, so Trivy and the
# SBOM see the Rust crates of a `scratch` image (okf/ops/docker.md).
RUN cargo install cargo-auditable --locked --version 0.7.8
WORKDIR /src
COPY . .
# Zone V3 is the same image built with `--build-arg FEATURES=zone-v3`
# (okf/architecture/zones.md); empty builds zone N.
ARG FEATURES=""
# Static binary: the musl target links statically by default (crt-static),
# so `scratch` needs no libc; the explicit target keeps proc-macros dynamic.
# The cache mounts keep compiled crates between the N and V3 builds of one
# builder; the binary is copied out in the same step.
ENV CARGO_INCREMENTAL=0
RUN --mount=type=cache,id=ulb-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=ulb-target,target=/src/target \
    cargo auditable build --release --locked --bin ulb-better-erp --target x86_64-unknown-linux-musl \
        ${FEATURES:+--features "$FEATURES"} \
    # Fails when the binary needs a shared library (`=>` lines of ldd).
    && if ldd target/x86_64-unknown-linux-musl/release/ulb-better-erp 2>&1 | grep '=>'; then \
        echo "ulb is not static" >&2; exit 1; \
    fi \
    && mkdir -p /out/app/storage/app/public /out/app/storage/app/private /out/app/storage/logs /out/app/storage/framework /out/app/storage/backups /out/run/ulb-secrets /out/run/ulb-keycloak \
    && cp target/x86_64-unknown-linux-musl/release/ulb-better-erp /out/ulb \
    && cp -R resources/views /out/app/views

FROM scratch
COPY --from=server /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=tzdata /usr/share/zoneinfo /usr/share/zoneinfo
COPY --from=server /out/ulb /ulb
COPY --from=server /out/app/views /app/resources/views
COPY --from=client /src/public /app/public
COPY --from=server --chown=65532:65532 /out/app/storage /app/storage
# Empty and owned by the app user, so a named volume mounted here is writable for `secrets:init`.
COPY --from=server --chown=65532:65532 /out/run/ulb-secrets /run/ulb-secrets
# The same for the demo's Keycloak realm (`demo:keycloak-realm`, compose.keycloak.yaml).
COPY --from=server --chown=65532:65532 /out/run/ulb-keycloak /run/ulb-keycloak
WORKDIR /app
USER 65532:65532
ENV APP_ENV=production APP_DEBUG=false APP_BASE_PATH=/app \
    SERVER_HOST=0.0.0.0 SERVER_PORT=8000 LOG_CHANNEL=stderr \
    SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt TZ=UTC
EXPOSE 8000
HEALTHCHECK --interval=10s --timeout=5s --start-period=10s --retries=3 CMD ["/ulb", "healthcheck"]
ENTRYPOINT ["/ulb"]
CMD ["serve"]
