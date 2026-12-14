# Carpeta de trabajo en el servidor

- Todo lo que crees en `/trabajo` llega solo al PC del usuario cuando está prendido, cada 10 minutos. No se copian `node_modules`, `.git`, `target`, `.venv`, `__pycache__`, `.cache`, `.next` ni archivos de más de 200 MB.
- Lo terminado que deba llegar y **borrarse del servidor** va en `/trabajo/bandeja` (prepáralo en otra carpeta y muévelo con `mv`).
- Limpieza diaria (07:00 UTC): las carpetas regenerables sin uso en 7 días se borran; lo de una sesión cerrada pasa a la bandeja; lo de una sesión abierta pasa a la bandeja cada 7 días, salvo `.git`, lo tocado en las últimas 24 h y todo si hay un agente trabajando en ese momento. Lo que sigas usando sin cambiarlo puede irse al PC: vuelve a pedirlo si hace falta.
- Si el servidor se queda sin RAM o disco, o `/trabajo` pasa de 10 GB, los agentes se detienen solos. Borra los temporales grandes.