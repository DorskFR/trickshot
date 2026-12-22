FROM rust:1.100-alpine@sha256:18f976945a72e7862f00f6aa3b3c96e4abb0db4316dbb098498b0eb1b936c915 AS builder
RUN apk add --no-cache musl-dev \
    && cargo install cargo-auditable --version 0.7.8 --locked
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo auditable build --release --locked -p trickshot

FROM ghcr.io/dorskfr/base-alpine:3.24@sha256:362703c19ee8e3004e86b0d787dd333e590a4ec8bdf4301b8423a714a56e33a1
USER root
RUN apk add --no-cache chromium fontconfig font-liberation font-noto-cjk \
    && install -d -o 65532 -g 65532 /data /home/nonroot
COPY --from=builder /app/target/release/trickshot /usr/local/bin/trickshot
ENV TRICKSHOT_BIND=0.0.0.0:8900 \
    TRICKSHOT_CHROME_BIN=/usr/bin/chromium
EXPOSE 8900
USER 65532:65532
CMD ["trickshot"]
