# Só para fazer libbindnet_p2p.so; o NDK ocupa cerca de 2,5 GB.
FROM rust:1.100-slim-bookworm
ARG NDK=r28c
RUN apt-get update && apt-get install -y --no-install-recommends curl unzip ca-certificates && rm -rf /var/lib/apt/lists/* \
 && curl -fsSL -o /tmp/ndk.zip https://dl.google.com/android/repository/android-ndk-$NDK-linux.zip \
 && unzip -q /tmp/ndk.zip -d /opt && mv /opt/android-ndk-$NDK /opt/ndk && rm /tmp/ndk.zip \
 && rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
WORKDIR /src
