#!/bin/sh
# Escreve, a partir de `symbols.txt`, as listas (.tbd) que o ligador precisa para saber em que
# biblioteca do macOS está cada função. São só nomes públicos, escritos por nós: não há aqui
# nada do SDK da Apple. Num Mac não fazem falta, porque o Xcode já as traz.
# Uso: stubs.sh <pasta de saída>
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"

grep -v '^#' "$here/symbols.txt" | while IFS=: read -r library path symbols; do
  [ -n "$library" ] || continue
  case $library in
    lib*) file=$out/$library.tbd ;;
    *)
      mkdir -p "$out/$library.framework"
      file=$out/$library.framework/$library.tbd
      ;;
  esac
  names=$(echo "$symbols" | sed 's/^ *//; s/ *$//; s/  */, _/g; s/^\(.\)/_\1/')
  {
    echo '--- !tapi-tbd'
    echo 'tbd-version: 4'
    echo 'targets: [ x86_64-macos, arm64-macos ]'
    echo "install-name: '$path'"
    [ -z "$names" ] || printf "exports:\n  - targets: [ x86_64-macos, arm64-macos ]\n    symbols: [ %s ]\n" "$names"
    echo '...'
  } > "$file"
done
