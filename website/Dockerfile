# syntax=docker/dockerfile:1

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
ENV WEBSITE_DIR=/srv/website WEBSITE_BIND=0.0.0.0:8080 FEEDBACK_DB=/data/feedback.db
VOLUME /data
EXPOSE 8080
USER nobody
ENTRYPOINT ["media-cabinet-website"]
