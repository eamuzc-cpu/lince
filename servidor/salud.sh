#!/bin/sh
# Docker lo corre cada 2 minutos. Protege al servidor (y a la web que comparte con Lince): si falta RAM o disco,
# o el trabajo pasa del tope, detiene a los agentes, apaga los sistemas automáticos y deja un aviso que llega al PC.
# Nunca borra archivos.
url=http://127.0.0.1:7878
curl -fsS -m 10 -o /dev/null "$url/api/sesiones" || { echo "Lince no responde"; exit 1; }
ram=$(awk '/MemAvailable/ {print int($2 / 1024)}' /proc/meminfo)   # /proc/meminfo es el del servidor entero
disco=$(df -Pm /trabajo | awk 'NR == 2 {print $4}')
usado=$(nice -n 19 du -sm /trabajo 2>/dev/null | cut -f1)
motivo=""
ram_min=${RAM_MIN_MB:-1024}; disco_min=${DISCO_MIN_MB:-5120}   # se ajustan en docker-compose.yml
[ "${ram:-99999}" -lt "$ram_min" ] && motivo="RAM libre del servidor: $ram MB (mínimo $ram_min)."
[ "${disco:-99999}" -lt "$disco_min" ] && motivo="$motivo Disco libre: $disco MB (mínimo $disco_min)."
[ "${usado:-0}" -ge "${TOPE_MB:-10240}" ] && motivo="$motivo El trabajo ocupa $usado MB (tope ${TOPE_MB:-10240})."
[ -z "$motivo" ] && exit 0
lince-parar >/dev/null 2>&1
aviso="/trabajo/bandeja/AVISO-servidor-$(date +%F-%Hh).txt"   # uno por hora como máximo
[ -f "$aviso" ] || printf 'Lince detuvo a los agentes para proteger el servidor.\n%s\nVuelve a mandar la orden cuando se libere espacio o memoria.\n' "$motivo" > "$aviso"
echo "PROTECCIÓN:$motivo Agentes detenidos y sistemas apagados."
exit 1