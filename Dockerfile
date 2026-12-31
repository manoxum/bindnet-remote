# Compila o agente de controle remoto para os sistemas do programa de computador. O Docker só
# é preciso aqui: a saída são os executáveis, que o programa em Go leva dentro.
# Uma glibc antiga serve para todas as distribuições mais recentes. Para macOS liga-se com o
# zig e com as listas de `apple/`: não entra aqui nada do SDK da Apple.
# Versao fixa: com «rust:1» a imagem mudou sozinha para o 1.101 (2026-12-29) e o agente do
# Windows passou a rebentar ao arrancar (0xC0000005). Só se sobe depois de ensaiado num Windows.
FROM rust:1.100.1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS build
RUN apt-get update \
  && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 gcc-aarch64-linux-gnu libc6-dev-arm64-cross python3-pip \
  && rm -rf /var/lib/apt/lists/* \
  && pip install --no-cache-dir --break-system-packages ziglang==0.15.2 cargo-zigbuild==0.25.1 \
  && rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu x86_64-apple-darwin aarch64-apple-darwin
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
  CARGO_TARGET_X86_64_APPLE_DARWIN_RUSTFLAGS="-L /apple -C link-arg=-F/apple" \
  CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-L /apple -C link-arg=-F/apple" \
  MACOSX_DEPLOYMENT_TARGET=13.0
WORKDIR /src
COPY apple ./apple
RUN apple/stubs.sh /apple
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY p2p ./p2p
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
  mkdir -p /out/linux /out/windows /out/darwin \
  && pids="" \
  && for target in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu; do \
    cargo build --release --locked --target "$target" & pids="$pids $!"; done \
  && for pid in $pids; do wait "$pid" || exit 1; done \
  && pids="" \
  && for target in x86_64-apple-darwin aarch64-apple-darwin; do \
    cargo zigbuild --release --locked --target "$target" & pids="$pids $!"; done \
  && for pid in $pids; do wait "$pid" || exit 1; done \
  && cp target/x86_64-unknown-linux-gnu/release/bindnet-remote /out/linux/bindnet-remote-amd64 \
  && cp target/aarch64-unknown-linux-gnu/release/bindnet-remote /out/linux/bindnet-remote-arm64 \
  && cp target/x86_64-pc-windows-gnu/release/bindnet-remote.exe /out/windows/bindnet-remote-amd64.exe \
  && cp target/x86_64-apple-darwin/release/bindnet-remote /out/darwin/bindnet-remote-amd64 \
  && cp target/aarch64-apple-darwin/release/bindnet-remote /out/darwin/bindnet-remote-arm64

FROM scratch
COPY --from=build /out /
