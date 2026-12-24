# Image of the headless game server. CI builds the binary and passes its folder as the context:
#   docker build -f crates/server/Dockerfile <folder containing `server`>
FROM debian:trixie-slim

RUN useradd --system --no-create-home sukid && install -d -o sukid /saves
COPY --chmod=755 server /usr/local/bin/sukid-server
USER sukid

# UDP for the game, TCP on the same port for connect tokens. Set SUKID_PRIVATE_KEY to share the
# key with a token backend, otherwise it's random per process.
ENV SUKID_BIND=0.0.0.0:7777
# Players' trains: mount a volume there to keep them when the container is replaced.
ENV SUKID_SAVES=/saves
VOLUME /saves
EXPOSE 7777/udp 7777/tcp
# The server shuts down gracefully on SIGTERM (`docker stop`).
ENTRYPOINT ["sukid-server"]
