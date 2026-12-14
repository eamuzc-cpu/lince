# Lince sin ventana. Los binarios `lince` y `lince-ver` ya vienen compilados en esta carpeta.
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git ripgrep python3 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --uid 10001 lince
COPY lince.ejemplo.toml CLAUDE.trabajo.md /opt/lince/
COPY agente_nvidia.py /opt/lince/agentes/
COPY lince lince-ver arranque.sh salud.sh lince-parar /usr/local/bin/
COPY limpieza.py tunel.py /usr/local/bin/
# Solo la CLI de Tailscale: el servicio corre en su propio contenedor (lince-tailscale) y se habla por su socket.
COPY --from=tailscale/tailscale:stable /usr/local/bin/tailscale /usr/local/bin/tailscale
RUN printf '#!/bin/sh\nexec /usr/local/bin/tailscale --socket=/run/ts/tailscaled.sock "$@"\n' > /usr/local/bin/ts-lince \
 && chmod 755 /usr/local/bin/*
USER lince
WORKDIR /data
CMD ["arranque.sh"]
