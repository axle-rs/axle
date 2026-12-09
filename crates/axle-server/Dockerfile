FROM rust:1.100.1-slim-trixie AS build
WORKDIR /axle
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
COPY plugins/official.json plugins/official.json
COPY plugins/community/plugins.json plugins/community/plugins.json
RUN cargo build --release --locked -p axle-server && mkdir /data

FROM gcr.io/distroless/cc-debian13:nonroot
LABEL org.opencontainers.image.source="https://github.com/axle-rs/axle" \
      org.opencontainers.image.description="Self-hostable remote cache server for Axle" \
      org.opencontainers.image.licenses="MIT OR Apache-2.0"
COPY --from=build /axle/target/release/axle-server /usr/local/bin/axle-server
COPY LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.md /usr/share/doc/axle-server/
COPY --from=build --chown=65532:65532 /data /data
ENV AXLE_SERVER_ADDRESS=0.0.0.0:8080 \
    AXLE_SERVER_STORAGE=/data
VOLUME /data
EXPOSE 8080
USER nonroot
ENTRYPOINT ["/usr/local/bin/axle-server"]
