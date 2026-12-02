FROM rust:1.100.1-bookworm AS build
WORKDIR /src

COPY Cargo.toml Cargo.lock README.md ./
COPY crates/ crates/
COPY docs/library.md docs/library.md
COPY src/ src/
RUN cargo build --locked --release -p whatsrust --bin whatsrust

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 whatsrust \
    && useradd --uid 10001 --gid whatsrust --no-create-home --shell /usr/sbin/nologin whatsrust \
    && install -d -o whatsrust -g whatsrust -m 0700 /data

COPY --from=build /src/target/release/whatsrust /usr/local/bin/whatsrust
COPY LICENSE /usr/share/doc/whatsrust/LICENSE
COPY crates/whatsrust-engine/LICENSE /usr/share/doc/whatsrust/ENGINE-LICENSE

ENV WHATSRUST_DB=/data/session.db
WORKDIR /data
USER whatsrust
EXPOSE 8765
ENTRYPOINT ["whatsrust"]
CMD ["listen"]
