#!/bin/sh
# Instala o actualiza Lince en esta carpeta de un servidor Linux x64 con Docker. Repetirlo no borra datos.
set -eu
cd "$(dirname "$0")"
[ "$(id -u)" = 0 ] || { echo "Ejecútalo como root (hace falta para Docker y /usr/local/bin)."; exit 1; }
docker compose version >/dev/null || { echo "Falta Docker con «docker compose»."; exit 1; }
for d in datos home trabajo tunel tailscale; do
    [ -d "$d" ] || install -d -m 700 -o 10001 -g 10001 "$d"
done
[ -d ts-sock ] || install -d -m 755 -o 10001 -g 10001 ts-sock
[ -f claves.env ] || install -m 600 /dev/null claves.env   # llaves de API (NVIDIA, DeepSeek): solo root las lee
docker compose up -d --build
install -m 644 lince-limpieza.cron /etc/cron.d/lince-limpieza
install -m 755 lince-servidor.sh /usr/local/bin/lince
echo "Listo. Escribe: lince"
