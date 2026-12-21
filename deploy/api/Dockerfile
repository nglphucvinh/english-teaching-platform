FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && apt-get clean && rm -rf /var/lib/apt/lists/*
COPY --chmod=0555 english-platform-backend /usr/local/bin/platform
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/platform"]
