# Lince en un servidor

Lince sin ventana, en un contenedor aislado, que sigue trabajando con tu PC apagado.
Lo ves y lo manejas desde una terminal SSH, desde el botón «Servidor» de Lince en tu PC o desde la app del teléfono.
Necesita Linux x64 con Docker y unos 3 GB de memoria libres.

## Instalar

1. Clona este repositorio en el servidor y compila: `sh servidor/compilar.sh` (Docker, unos 15 min con 1 núcleo).
2. Copia la carpeta `servidor` a `/srv/lince` y ejecuta `sh /srv/lince/instalar.sh` como root.
3. Entra con `lince entrar`, instala la CLI de la IA que uses e inicia sesión en ella.
4. Las llaves de API (NVIDIA, DeepSeek) van en `/srv/lince/claves.env` (`NVIDIA_API_KEY=…`), que solo lee root.
   Reinicia con `docker compose restart lince`.

## Usar

| Desde | Cómo | Qué ves |
|---|---|---|
| Tu PC | Botón «Servidor» en la barra de Lince | El Lince del servidor completo, con 3D, en otra ventana |
| Una terminal | `ssh -t servidor lince` | Equipo, mensajes y órdenes en vivo |
| Una terminal | `ssh -t servidor lince hub` | El equipo dibujado en vivo |
| Una terminal | `ssh servidor lince estado` | El equipo una vez |
| Una terminal | `ssh servidor lince parar` | Detiene a todos los agentes |
| Tu teléfono | App de Lince por Tailscale | Las mismas sesiones del servidor |

Cerrar la ventana, la vista o perder la conexión no detiene el trabajo.

### Botón «Servidor» en el PC

En el `lince.toml` del PC, sección `[servidor]`, pon `remoto_ssh = "<alias>"`: el alias de `ssh` que entra al servidor sin
contraseña. El botón abre un túnel SSH hasta un socket del contenedor (`tunel/lince.sock`, solo lo alcanza root del
servidor) y muestra ese Lince en `http://127.0.0.1:7880`. No abre puertos en el servidor.

### Teléfono

`docker exec lince-servidor ts-lince up --hostname=lince-servidor` une el contenedor a tu red de Tailscale (solo tu red,
nunca pública). Después activa el acceso móvil en Lince y escanea el código.

## Archivos

- **Espejo:** `python -I recibir.py servidor C:\ruta` trae al PC todo lo nuevo o cambiado de `trabajo` (sin carpetas
  regenerables como `node_modules`). Si editaste el archivo en el PC, la versión del servidor queda al lado.
- **Bandeja:** lo que pasa a `trabajo/bandeja` se copia, se compara su huella SHA-256 y solo entonces se borra del servidor.
- **Limpieza diaria** (cron a las 07:00 UTC): carpetas regenerables sin uso en 7 días se borran; lo de sesiones cerradas va
  a la bandeja; lo de sesiones abiertas, cada 7 días (menos lo tocado en 24 h, `.git` y lo que usa un agente trabajando).

## Protección

- 3 GB de memoria, 1 núcleo, 512 procesos y prioridad baja de CPU frente a otros servicios del servidor.
- Cada 2 minutos: si quedan menos de 1 GB de RAM o 10 GB de disco, o `trabajo` pasa de 10 GB, se detienen los agentes y
  queda un aviso en la bandeja. Nunca se borra nada sin entregar.
- No publica puertos. Las llaves guardadas en Configuración usan el cifrado de Windows y aquí no sirven: usa `claves.env`.
- Hora local: escribe `TZ=Continente/Ciudad` en un archivo `.env` junto a `docker-compose.yml`.

## Desinstalar

`docker compose -f /srv/lince/docker-compose.yml down` detiene todo. Tus datos siguen en `/srv/lince` hasta que los borres.