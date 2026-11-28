VERSION 0.6
FROM alpine:3.19
WORKDIR /src

build:
    FROM rust:alpine3.19
    RUN apk update \
        && apk add \
            git \
            gcc \
            g++ \
            pkgconfig

    COPY . /src
    WORKDIR /src
    RUN cargo build --release
    SAVE ARTIFACT /src/target/release/kodestats AS LOCAL ./kodestats

docker:
    COPY +build/kodestats /usr/local/bin/
    WORKDIR /src
    ENTRYPOINT [ "kodestats" ]
    CMD [ "--help" ]
    ARG image_name=kodestats:latest
    SAVE IMAGE --push $image_name
