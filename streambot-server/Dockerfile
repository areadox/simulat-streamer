# Streambot-Server – Build in zwei Stufen, am Ende ein kleines Debian-Image
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p streambot

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/streambot /usr/local/bin/streambot
ENV STREAMBOT_DATA_DIR=/data \
    STREAMBOT_FILES_DIR=/data/files \
    TZ=Europe/Berlin
VOLUME /data
EXPOSE 8080 8091
CMD ["streambot"]
