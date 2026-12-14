#!/bin/sh
# Se instala como /usr/local/bin/lince en el servidor. `lince` abre la vista; `lince estado` la muestra una vez.
c=lince-servidor
case "$1" in
    entrar) exec docker exec -it "$c" bash ;;
    parar) exec docker exec "$c" lince-parar ;;
    -h|--help|ayuda) echo "lince | lince hub | lince estado | lince parar (detiene a todos los agentes) | lince entrar (consola del contenedor, para iniciar sesión en las IA)"; exit 0 ;;
esac
[ "$(docker inspect -f '{{.State.Health.Status}}' "$c" 2>/dev/null)" = unhealthy ] &&
    docker inspect -f '{{range .State.Health.Log}}{{.Output}}{{end}}' "$c" | tail -n 1
# Sin -i: si no, se comería la entrada del guion que lo llame.
[ "$1" = estado ] && exec docker exec "$c" lince-ver estado
if [ -t 0 ] && [ -t 1 ]; then exec docker exec -it "$c" lince-ver "$@"; fi
exec docker exec -i "$c" lince-ver "$@"
