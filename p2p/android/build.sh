#!/bin/sh
# libbindnet_p2p.so para o app Android, dentro da imagem de p2p/android/Dockerfile:
#   docker build -t bindnet-p2p-android p2p/android
#   docker run --rm -v "$PWD":/src bindnet-p2p-android p2p/android/build.sh <pasta jniLibs>
# «build.sh check» faz a do próprio computador e ensaia-a com o Java que houver.
set -eu
make() { cargo rustc -p bindnet-p2p --lib --release --features android --crate-type cdylib "$@"; }
# A pasta de compilação pode ser partilhada entre projetos (~/.cargo/config.toml): pergunta-se ao cargo.
target=${CARGO_TARGET_DIR:-$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')}
if [ "${1:-}" = check ]; then
    make
    classes=$(mktemp -d)
    javac -d "$classes" p2p/android/NativeDirect.java
    exec java -cp "$classes" -Djava.library.path="$target/release" com.bindnet.node.core.direct.NativeDirect
fi
out=${1:?pasta de saída}
bin=$(echo "${ANDROID_NDK_HOME:-/opt/ndk}"/toolchains/llvm/prebuilt/*/bin)
api=26
build() { # ABI, alvo do Rust, prefixo do compilador
    name=$(echo "$2" | tr 'a-z-' 'A-Z_')
    export "CC_$(echo "$2" | tr - _)=$bin/$3$api-clang" "AR_$(echo "$2" | tr - _)=$bin/llvm-ar" "CARGO_TARGET_${name}_LINKER=$bin/$3$api-clang"
    # Páginas de 16 KB: obrigatórias nos celulares novos.
    make --target "$2" -- -C link-arg=-Wl,-z,max-page-size=16384
    mkdir -p "$out/$1"
    cp "$target/$2/release/libbindnet_p2p.so" "$out/$1/"
}
build arm64-v8a aarch64-linux-android aarch64-linux-android
build armeabi-v7a armv7-linux-androideabi armv7a-linux-androideabi
build x86_64 x86_64-linux-android x86_64-linux-android
