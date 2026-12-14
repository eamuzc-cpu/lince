"""Limpieza diaria de /trabajo (la corre el cron del servidor, con prioridad mínima).

1. Borra carpetas regenerables (node_modules, target, .venv, cachés) que nadie tocó en 7 días. Nunca viajan al PC.
2. Lo de una sesión cerrada pasa a la bandeja: el PC lo recibe, lo verifica y solo entonces se borra del servidor.
3. Lo de una sesión abierta se queda; a los 7 días de su último envío pasa igual a la bandeja (menos lo tocado en las últimas 24 h).
La bandeja se vacía cuando el PC está prendido; si el PC está apagado, nada se pierde: espera ahí.
"""
import json
import os
import shutil
import sys
import time
import urllib.request
from pathlib import Path

DIA = 86400
PESADO = {"node_modules", "target", ".venv", "venv", "__pycache__", ".cache", ".next"}
FIJOS = {"bandeja", "CLAUDE.md"}


def ultima_vez(p: Path) -> float:
    """La fecha del archivo más nuevo dentro de una carpeta (la de la carpeta cambia con solo crearle algo)."""
    if not p.is_dir() or p.is_symlink():
        return p.lstat().st_mtime
    m = 0.0
    for base, _, archivos in os.walk(p):
        for n in archivos:
            try:
                m = max(m, os.lstat(os.path.join(base, n)).st_mtime)
            except OSError:
                pass
    return m or p.lstat().st_mtime


def borrar_pesado(raiz: Path, ahora: float) -> list[str]:
    borrados = []
    for base, dirs, _ in os.walk(raiz):
        if Path(base) == raiz and "bandeja" in dirs:
            dirs.remove("bandeja")
        for d in list(dirs):
            if d in PESADO:
                dirs.remove(d)
                p = Path(base, d)
                if ahora - ultima_vez(p) > 7 * DIA:
                    shutil.rmtree(p, ignore_errors=True)
                    borrados.append(str(p.relative_to(raiz)))
    return borrados


def a_bandeja(raiz: Path, entrada: Path, ahora: float, quieto: float, saltar: set = PESADO) -> int:
    """Mueve a bandeja/trabajo/<ruta> los archivos sin cambios en `quieto` segundos. Así llegan al mismo lugar del espejo."""
    n, destino = 0, raiz / "bandeja" / "trabajo"
    archivos = [entrada] if entrada.is_file() else [Path(b, a) for b, d, fs in os.walk(entrada) for a in fs
                                                     if not (set(Path(b).relative_to(raiz).parts) & saltar)]
    for f in archivos:
        try:
            if f.is_symlink() or ahora - f.stat().st_mtime < quieto:
                continue
            final = destino / f.relative_to(raiz)
            final.parent.mkdir(parents=True, exist_ok=True)
            if final.exists():  # aún no lo recogió el PC: espera al próximo día
                continue
            os.rename(f, final)
            n += 1
        except OSError as e:
            print(f"no se pudo mover {f}: {e}")
    if entrada.is_dir():  # carpetas que quedaron vacías
        for base, dirs, archivos in sorted(os.walk(entrada), key=lambda x: -len(x[0])):
            if not dirs and not archivos:
                try:
                    os.rmdir(base)
                except OSError:
                    pass
    return n


def limpiar(raiz: Path, carpetas_abiertas: list[str], estado: dict, ahora: float, ocupadas: tuple = ()) -> dict:
    raiz = raiz.resolve()
    abiertas = [Path(c).resolve() for c in carpetas_abiertas]
    ocupadas = {Path(c).resolve() for c in ocupadas}
    res = {"pesado": borrar_pesado(raiz, ahora), "cerradas": 0, "semana": 0}
    vencidas = set()
    for e in sorted(raiz.iterdir()):
        if e.name in FIJOS or e.name.startswith("."):
            continue
        r = e.resolve()
        # la sesión más específica que usa esta entrada (la de /trabajo cubre todo lo que no tenga otra)
        duenas = [a for a in abiertas if a == r or a in r.parents or r in a.parents]
        if not duenas:
            res["cerradas"] += a_bandeja(raiz, e, ahora, 3600)
            continue
        clave = str(max(duenas, key=lambda a: len(a.parts)))
        inicio = estado.setdefault(clave, ahora)
        # un agente trabajando ahí: no se le mueven los archivos; se intenta al día siguiente
        if ahora - inicio >= 7 * DIA and Path(clave) not in ocupadas:
            # .git se queda: sacar sus objetos rompería el repositorio de una sesión que sigue abierta
            res["semana"] += a_bandeja(raiz, e, ahora, DIA, PESADO | {".git"})
            vencidas.add(clave)
    for c in vencidas:
        estado[c] = ahora
    for c in list(estado):  # olvidar sesiones que ya no existen
        if Path(c) not in abiertas:
            del estado[c]
    return res


if __name__ == "__main__":
    raiz, archivo = Path(os.environ.get("TRABAJO", "/trabajo")), Path(os.environ.get("LIMPIEZA_ESTADO", "/data/limpieza.json"))
    try:
        with urllib.request.urlopen("http://127.0.0.1:7878/api/sesiones", timeout=20) as r:
            sesiones = json.load(r)
        carpetas = [s["carpeta"] for s in sesiones]
        ocupadas = [s["carpeta"] for s in sesiones if s.get("ocupado")]
    except (OSError, ValueError, KeyError) as e:
        sys.exit(f"Lince no responde ({e}): hoy no se limpia nada")
    try:
        estado = json.loads(archivo.read_text("utf-8"))
    except (OSError, ValueError):
        estado = {}
    res = limpiar(raiz, carpetas, estado, time.time(), ocupadas)
    archivo.write_text(json.dumps(estado), "utf-8")
    print(time.strftime("%F %T"), f"pesado borrado: {len(res['pesado'])} {res['pesado'][:5]}",
          f"| a la bandeja: {res['cerradas']} de sesiones cerradas, {res['semana']} por la semana")
