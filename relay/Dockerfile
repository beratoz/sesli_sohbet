# iroh-relay'i crates.io'dan sabit bir sürümle derleyen küçük imaj.
# Kullanım: relay/README.md ("Docker ile")
FROM rust:1-slim AS build
# Sürüm, uygulamanın kullandığı iroh ile aynı ailede tutulur (Cargo.lock: iroh 1.0.x).
ARG IROH_RELAY_VERSION=1.0.3
RUN cargo install iroh-relay --version ${IROH_RELAY_VERSION} --locked --features server \
    --root /out

FROM debian:stable-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /var/lib/iroh-relay iroh-relay \
    && mkdir -p /var/lib/iroh-relay/certs \
    && chown -R iroh-relay /var/lib/iroh-relay
COPY --from=build /out/bin/iroh-relay /usr/local/bin/iroh-relay
USER iroh-relay
WORKDIR /var/lib/iroh-relay
EXPOSE 80/tcp 443/tcp 7842/udp
ENTRYPOINT ["/usr/local/bin/iroh-relay", "--config-path", "/etc/iroh-relay/iroh-relay.toml"]
