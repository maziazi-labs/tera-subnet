# The runtime image of the validator, the miner, and the sidecar (Dokumentasi.md V-12).
#
#   docker build -t tera-subnet:local .
#
# The image carries the three binaries of a release, the sidecar wheel in its own virtual
# environment, and nothing else: no compiler, no source, no Cargo cache. The sandbox images
# are separate (`ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>:<version>`), because the
# validator pulls them by digest, so this image never carries a database.
#
# The published image of a release is `linux/amd64` only (V-12), and the hosted runner of
# GitHub Actions is `x86_64`, so the build there is native. A local build uses the
# architecture of the machine and is for development only.

# The builder compiles the three binaries with the toolchain of the repository
# (`rust-toolchain.toml`), so the image and a local build carry the same code.
FROM rust:1.99-bookworm AS builder
WORKDIR /src
# The parser of PostgreSQL (`pg_query`) binds its C code with `bindgen`, so the builder
# needs `libclang`. The hosted runner of GitHub Actions has it; a plain container does not.
RUN apt-get update \
    && apt-get install -y --no-install-recommends clang libclang-dev \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY xtask ./xtask
RUN cargo build --release --locked -p tera-validator -p tera-miner -p tera-cli \
    && strip target/release/tera-validator \
    && strip target/release/tera-miner \
    && strip target/release/tera-finops

# The wheel of the sidecar. `uv` builds it from the manifest of the sidecar, and the wheel
# carries the version of the release (`tera_sidecar-<version>-py3-none-any.whl`, V-12).
FROM python:3.12-slim-bookworm AS wheel
RUN pip install --no-cache-dir "uv==0.13.15"
COPY sidecar /src/sidecar
RUN uv build --wheel --out-dir /dist /src/sidecar

# The runtime: the three binaries, the sidecar in its own virtual environment, and the
# certificates of the chain connections. The state of the validator lives in
# `PGFIN_STORE_DIR`, so the directory is a volume of the host, never a layer of the image.
FROM python:3.12-slim-bookworm AS runtime
LABEL org.opencontainers.image.source="https://github.com/maziazi-labs/tera-subnet"
LABEL org.opencontainers.image.description="The validator, the miner, and the sidecar of tera-subnet."
ENV PATH="/opt/tera-venv/bin:${PATH}" \
    PGFIN_RUNTIME_DIR="/var/run/tera" \
    PGFIN_STORE_DIR="/var/lib/tera"
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=wheel /dist /tmp/wheel
RUN python3 -m venv /opt/tera-venv \
    && /opt/tera-venv/bin/pip install --no-cache-dir /tmp/wheel/tera_sidecar-*.whl \
    && rm -rf /tmp/wheel
COPY --from=builder /src/target/release/tera-validator /usr/local/bin/tera-validator
COPY --from=builder /src/target/release/tera-miner /usr/local/bin/tera-miner
COPY --from=builder /src/target/release/tera-finops /usr/local/bin/tera-finops
WORKDIR /var/lib/tera
# The image runs no node by itself: the operator starts the validator or the miner with the
# environment of section 6.9 (`PGFIN_NETWORK`, `PGFIN_STORE_DIR`, `PGFIN_SANDBOX_IMAGE`).
CMD ["tera-validator"]
