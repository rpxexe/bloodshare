# Only the server. The app is for Windows and is not in here.
FROM rust:1.100-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/wire crates/wire
COPY crates/server crates/server
RUN cargo build --release -p bloodshare-server --bin bloodshare-server

FROM debian:trixie-slim
COPY --from=build /src/target/release/bloodshare-server /usr/local/bin/
RUN mkdir /data && chown nobody /data
USER nobody
CMD ["bloodshare-server", "--data", "/data"]
