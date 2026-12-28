# syntax=docker/dockerfile:1
# check=skip=SecretsUsedInArgOrEnv
# (The password below is blank, so there's no secret in the image.)

FROM rust:1.97-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY migrations migrations
COPY src src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && cp target/release/media-cabinet-website /usr/local/bin/

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/media-cabinet-website /usr/local/bin/
COPY public /srv/website
RUN install -d -o nobody -g nogroup -m 700 /data
ENV WEBSITE_DIR=/srv/website
ENV WEBSITE_BIND=0.0.0.0:8080
ENV FEEDBACK_DB=/data/feedback.db

# To set when running it; blank is the same as not set. More in README.md.
# The sign-in for the feedback inbox at /inbox. The password needs at least 16
# characters. Without both, the inbox stays closed.
ENV FEEDBACK_USER=
ENV FEEDBACK_PASSWORD=
# The header the proxy in front puts the visitor's address in: X-Forwarded-For
# for Caddy. Leave it blank without a proxy.
ENV WEBSITE_IP_HEADER=

VOLUME /data
EXPOSE 8080
USER nobody
ENTRYPOINT ["media-cabinet-website"]
