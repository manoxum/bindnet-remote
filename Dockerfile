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
# Que plataformas compilar (por omissao, todas). Cada instalador pede so as suas: com «lto» cada
# alvo leva minutos, e um de Windows nao precisa dos de Linux nem dos de macOS.
ARG TARGETS="linux-amd64 linux-arm64 windows-amd64 darwin-amd64 darwin-arm64"
COPY apple ./apple
RUN apple/stubs.sh /apple
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY p2p ./p2p
COPY uac ./uac
# Os alvos pedidos compilam em paralelo. Cada um tem a sua pasta «target»: com uma so, o cargo
# tranca-a e um espera pelo outro. E cada cargo-zigbuild tem a sua pasta de atalhos do zig: com
# uma so, os dois de macOS criavam-nos ao mesmo tempo e um falhava («File exists»).
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target <<'BUILD'
set -eu
build() { # build <plataforma>
  tool=build suffix=
  case "$1" in
    linux-amd64) triple=x86_64-unknown-linux-gnu ;;
    linux-arm64) triple=aarch64-unknown-linux-gnu ;;
    windows-amd64) triple=x86_64-pc-windows-gnu suffix=.exe ;;
    darwin-amd64) triple=x86_64-apple-darwin tool=zigbuild ;;
    darwin-arm64) triple=aarch64-apple-darwin tool=zigbuild ;;
    *) echo "[bindnet-remote] plataforma desconhecida: $1" >&2; return 1 ;;
  esac
  CARGO_TARGET_DIR="target/$1" CARGO_ZIGBUILD_CACHE_DIR="/tmp/zigbuild-$1" \
    cargo "$tool" --release --locked --target "$triple"
  mkdir -p "/out/${1%-*}"
  # O ajudante dos ecrãs de UAC: executável à parte, que vai no pacote do Windows.
  if [ "$1" = windows-amd64 ]; then
    CARGO_TARGET_DIR="target/$1" cargo build --release --locked --target "$triple" -p bindnet-uac
    cp "target/$1/$triple/release/bindnet-uac.exe" /out/windows/bindnet-uac.exe
  fi
  cp "target/$1/$triple/release/bindnet-remote$suffix" "/out/${1%-*}/bindnet-remote-${1#*-}$suffix"
}
pids=""
for platform in $TARGETS; do
  build "$platform" & pids="$pids $!"
done
[ -n "$pids" ] || { echo "[bindnet-remote] TARGETS vazio" >&2; exit 1; }
for pid in $pids; do wait "$pid"; done
BUILD

FROM scratch
COPY --from=build /out /
