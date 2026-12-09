# Cómo contribuir a Lince

Lince es código abierto (licencia MIT) y las mejoras de la comunidad son bienvenidas.

## Antes de empezar
- Abre un *issue* contando qué quieres cambiar, sobre todo si es grande.
- Un cambio por *pull request*, con una descripción corta de para qué sirve.

## Antes de enviar
```powershell
cargo test
cargo clippy --all-targets -- -D warnings
```
- Si tocas la interfaz, adjunta una captura hecha con datos de ejemplo.
- No incluyas llaves, tokens, rutas de tu equipo ni datos personales, tampoco en las pruebas (usa valores inventados).

## Estilo
- La interfaz y los comentarios van en español.
- El camino más corto que funcione: sin dependencias nuevas para unas pocas líneas.

## Licencia de tus aportes
Al enviar un cambio aceptas que se publique bajo la misma licencia MIT del proyecto.

## Seguridad
Si encuentras un problema de seguridad, no publiques los detalles en un *issue*: escríbele primero a quien mantiene el repositorio.
