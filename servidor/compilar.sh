#!/bin/sh
# Compila lince y lince-ver para el contenedor (Linux x64) con Docker, sin instalar Rust. Desde la raíz del repositorio:
#   sh servidor/compilar.sh
# Usa 1 núcleo y 3 GB para no quitarle recursos a otros servicios del servidor. Deja los binarios en servidor/.
set -eu
cd "$(dirname "$0")/.."
nice -n 19 docker run --rm --cpus 1 --memory 3g -v "$PWD":/src -v lince-cargo:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/src/target-linux -w /src rust:1.99-slim-bookworm \
  cargo build --release --locked --bin lince --bin lince-ver
cp target-linux/release/lince target-linux/release/lince-ver servidor/
echo "Listo. Copia la carpeta servidor a /srv/lince y ejecuta: sh /srv/lince/instalar.sh"