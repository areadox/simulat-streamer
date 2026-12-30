# Simulat-Streamer – Build in zwei Stufen, am Ende ein kleines Debian-Image.
# Build-Kontext ist das ganze Repo (siehe docker-compose.yml), damit die
# mitgelieferten Overlays (alert-, shoutout-, werbe-, sound-, subathon-, soundboard-, roulette-, spielautomat-, zaehler-, chat-, maskottchen-, eve-, steam- und musik-overlay) ins Image kommen.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY streambot-server/ .
RUN cargo build --release --locked -p streambot

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata ffmpeg \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/streambot /usr/local/bin/streambot
COPY alert-overlay/ /app/overlays/alert-overlay/
COPY shoutout-overlay/ /app/overlays/shoutout-overlay/
COPY werbe-overlay/ /app/overlays/werbe-overlay/
COPY vip-overlay/ /app/overlays/vip-overlay/
COPY abspann-overlay/ /app/overlays/abspann-overlay/
COPY sound-overlay/ /app/overlays/sound-overlay/
COPY subathon-overlay/ /app/overlays/subathon-overlay/
COPY soundboard-overlay/ /app/overlays/soundboard-overlay/
COPY roulette-overlay/ /app/overlays/roulette-overlay/
COPY spielautomat-overlay/ /app/overlays/spielautomat-overlay/
COPY zaehler-overlay/ /app/overlays/zaehler-overlay/
COPY chat-overlay/ /app/overlays/chat-overlay/
COPY maskottchen-overlay/ /app/overlays/maskottchen-overlay/
COPY eve-overlay/ /app/overlays/eve-overlay/
COPY steam-overlay/ /app/overlays/steam-overlay/
COPY musik-overlay/ /app/overlays/musik-overlay/
COPY LICENSE streambot-server/crates/sb-api/web/lizenzen.txt /app/
ENV STREAMBOT_DATA_DIR=/data \
    STREAMBOT_FILES_DIR=/data/files \
    STREAMBOT_BUNDLED_DIR=/app/overlays \
    TZ=Europe/Berlin
VOLUME /data
EXPOSE 8080 8091 8092
CMD ["streambot"]
