#!/bin/sh
# La primera vez deja la configuración y la carpeta de trabajo; después solo arranca. Nunca pisa lo que ya existe.
set -e
mkdir -p /data/Lince /trabajo/bandeja
if [ ! -f /data/Lince/lince.toml ]; then
    sed 's|^\[proyecto\]|[proyecto]\ncarpeta = "/trabajo"|' /opt/lince/lince.ejemplo.toml > /data/Lince/lince.toml.nuevo
    mv /data/Lince/lince.toml.nuevo /data/Lince/lince.toml
fi
[ -f /trabajo/CLAUDE.md ] || cp /opt/lince/CLAUDE.trabajo.md /trabajo/CLAUDE.md
# puente del túnel SSH del PC (botón «Servidor» de Lince en el PC)
[ -d /run/tunel ] && while :; do python3 -I /usr/local/bin/tunel.py; sleep 2; done &
exec lince --sin-ventana
