"""Trae al PC lo que el servidor dejó en la bandeja y, solo cuando la copia está verificada, lo borra allá.

    python -I recibir.py servidor C:\\ruta\\de\\destino

Nunca pisa un archivo del PC: si ya hay otro distinto con ese nombre, guarda la versión del servidor al lado.
Todo corre dentro del contenedor, con su usuario sin permisos: nada de lo que haya en la bandeja toca el resto del servidor.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

BANDEJA = "/trabajo/bandeja"
RESERVADOS = {"con", "prn", "aux", "nul", *(f"{n}{i}" for n in ("com", "lpt") for i in range(1, 10))}

def guiones(bandeja: str) -> tuple[str, str, str]:
    """Listar, enviar y borrar, en `sh`. Sin comillas simples: por SSH viajan dentro de unas."""
    return (
        # Un archivo que acaba de cambiar puede estar a medio escribir: queda para la próxima.
        f"cd {bandeja} && nice -n 19 find . -type f -mmin +1 -exec sha256sum -z {{}} +",
        f"cd {bandeja} && nice -n 19 tar --null --no-recursion -T - -cf -",
        # Se borra solo si sigue siendo el mismo archivo que se copió.
        f"cd {bandeja} && while IFS= read -r h && IFS= read -r p; do "
        '[ "$(sha256sum < "$p" | cut -c1-64)" = "$h" ] && rm -f -- "$p" && echo ok; done; '
        "find . -mindepth 1 -type d -empty -mmin +60 -delete",
    )


def en_windows(ruta: str) -> Path:
    """`./a/b:c.txt` → `a/b_c.txt`. Nunca devuelve una ruta que salga del destino."""
    partes = []
    for p in ruta.split("/"):
        if p in ("", "."):
            continue
        p = re.sub(r'[<>:"\\|?*\x00-\x1f]', "_", p).rstrip(". ") or "_"
        if p.split(".")[0].strip().lower() in RESERVADOS:
            p = "_" + p
        partes.append(p)
    if not partes:
        raise ValueError(f"ruta vacía: {ruta!r}")
    return Path(*partes)


def sha(ruta: Path) -> str:
    with open(ruta, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def colocar(temporal: Path, final: Path, huella: str) -> Path:
    """Mueve sin pisar. Si ya está el mismo contenido, no lo repite."""
    final.parent.mkdir(parents=True, exist_ok=True)
    candidato, n = final, 1
    while True:
        if candidato.is_file() and sha(candidato) == huella:
            temporal.unlink()
            return candidato
        try:
            if os.name != "nt" and candidato.exists():
                raise FileExistsError  # fuera de Windows `rename` sí pisa
            os.rename(temporal, candidato)
            return candidato
        except FileExistsError:
            marca = time.strftime("%Y-%m-%d") + (f" {n}" if n > 1 else "")
            candidato, n = final.with_name(f"{final.stem} (servidor {marca}){final.suffix}"), n + 1


def recibir(remoto: Callable[[str], list[str]], destino: Path, bandeja: str = BANDEJA) -> int:
    """`remoto` convierte un guion de `sh` en el comando que lo ejecuta junto a la bandeja. Devuelve cuántos archivos quedaron en el PC."""
    listar, enviar, borrar = guiones(bandeja)
    sin_ventana = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}

    def correr(guion: str, entrada: bytes = b"") -> bytes:
        r = subprocess.run(remoto(guion), input=entrada, capture_output=True, timeout=3600, **sin_ventana)
        if r.returncode:
            raise RuntimeError(r.stderr.decode("utf-8", "replace").strip() or f"el servidor devolvió {r.returncode}")
        return r.stdout

    huellas = {}
    for linea in correr(listar).split(b"\0"):
        if not linea:
            continue
        ruta = linea[66:].decode("utf-8", "surrogateescape")
        if any(ord(c) < 32 or 0xD800 <= ord(c) <= 0xDFFF for c in ruta):
            print(f"nombre ilegible, se queda en el servidor: {ruta!r}")
            continue
        huellas[ruta] = linea[:64].decode()
    if not huellas:
        return 0
    destino.mkdir(parents=True, exist_ok=True)
    copiados = []
    # En el mismo disco que el destino: así el paso final es un cambio de nombre, entero o nada.
    with tempfile.TemporaryDirectory(prefix=".recibiendo-", dir=destino) as tmp, tempfile.TemporaryFile() as lista:
        lista.write(b"".join(r.encode() + b"\0" for r in huellas))
        lista.seek(0)
        with subprocess.Popen(remoto(enviar), stdin=lista, stdout=subprocess.PIPE, **sin_ventana) as p:
            try:
                with tarfile.open(fileobj=p.stdout, mode="r|") as tar:
                    for i, m in enumerate(tar):
                        huella = huellas.get(m.name) or huellas.get("./" + m.name)
                        datos = tar.extractfile(m) if m.isreg() and huella else None
                        if datos is None:
                            continue
                        temporal, h = Path(tmp, str(i)), hashlib.sha256()
                        with open(temporal, "xb") as f:
                            while trozo := datos.read(1 << 20):
                                h.update(trozo)
                                f.write(trozo)
                            f.flush()
                            os.fsync(f.fileno())
                        if h.hexdigest() != huella:
                            print(f"cambió mientras se copiaba, queda para la próxima: {m.name}")
                            temporal.unlink()
                            continue
                        try:
                            final = colocar(temporal, destino / en_windows(m.name), huella)
                        except OSError as e:
                            print(f"no se pudo guardar {m.name} ({e}): se queda en el servidor")
                            continue
                        copiados.append((huella, m.name if m.name in huellas else "./" + m.name))
                        print(f"recibido: {final}")
            except tarfile.ReadError as e:
                print(f"se cortó la conexión ({e}); lo que falta sigue en el servidor")
    if copiados:
        borrados = correr(borrar, "".join(f"{h}\n{r}\n" for h, r in copiados).encode()).count(b"ok")
        print(f"{len(copiados)} en el PC, {borrados} borrados del servidor")
    return len(copiados)


# Espejo: todo el trabajo del servidor llega al PC (lo nuevo o cambiado), sin borrar nada en ningún lado.
TRABAJO = "/trabajo"
PESADO = ("bandeja", "node_modules", ".git", "target", ".venv", "venv", "__pycache__", ".cache", ".next")
TOPE = 200 << 20  # shortcut: un archivo de más de 200 MB no se copia (se avisa); subirlo si hace falta


def guiones_espejo(raiz: str) -> tuple[str, str]:
    """Listar (fecha/tamaño/ruta, sin leer los archivos: casi no carga el servidor) y enviar. Sin comillas simples."""
    poda = " -o ".join(f"-name {n}" for n in PESADO)
    return (
        f"cd {raiz} && nice -n 19 find . -mindepth 1 \\( {poda} \\) -prune -o -type f -mmin +1 -printf %T@/%s/%p\\\\0",
        f"cd {raiz} && nice -n 19 tar --null --no-recursion -T - -cf -",
    )


def espejar(remoto: Callable[[str], list[str]], destino: Path, raiz: str = TRABAJO) -> int:
    """Trae al PC lo nuevo o cambiado. Lo que editaste en el PC no se pisa: la versión del servidor queda al lado."""
    listar, enviar = guiones_espejo(raiz)
    sin_ventana = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}
    archivo = destino / ".espejo.json"
    try:
        estado = json.loads(archivo.read_text("utf-8"))
    except (OSError, ValueError):
        estado = {}
    r = subprocess.run(remoto(listar), capture_output=True, timeout=600, **sin_ventana)
    if r.returncode:
        raise RuntimeError(r.stderr.decode("utf-8", "replace").strip() or f"el servidor devolvió {r.returncode}")
    cambios = {}
    for linea in r.stdout.split(b"\0"):
        try:
            fecha, tam, ruta = linea.decode("utf-8").split("/", 2)
        except (UnicodeDecodeError, ValueError):
            continue
        if any(ord(c) < 32 for c in ruta) or estado.get(ruta, {}).get("f") == f"{fecha}/{tam}":
            continue
        if int(tam) > TOPE:
            print(f"muy grande, queda en el servidor: {ruta}")
            continue
        cambios[ruta] = f"{fecha}/{tam}"
    if not cambios:
        return 0
    destino.mkdir(parents=True, exist_ok=True)
    n = 0
    with tempfile.TemporaryDirectory(prefix=".espejo-", dir=destino) as tmp, tempfile.TemporaryFile() as lista:
        lista.write(b"".join(r.encode() + b"\0" for r in cambios))
        lista.seek(0)
        with subprocess.Popen(remoto(enviar), stdin=lista, stdout=subprocess.PIPE, **sin_ventana) as p:
            try:
                with tarfile.open(fileobj=p.stdout, mode="r|") as tar:
                    for i, m in enumerate(tar):
                        ruta = m.name if m.name in cambios else "./" + m.name
                        datos = tar.extractfile(m) if m.isreg() and ruta in cambios else None
                        if datos is None:
                            continue
                        temporal, h = Path(tmp, str(i)), hashlib.sha256()
                        with open(temporal, "xb") as f:
                            while trozo := datos.read(1 << 20):
                                h.update(trozo)
                                f.write(trozo)
                        huella, final = h.hexdigest(), destino / en_windows(ruta)
                        try:
                            final.parent.mkdir(parents=True, exist_ok=True)
                            if final.is_file() and sha(final) not in (estado.get(ruta, {}).get("h"), huella):
                                final = colocar(temporal, final, huella)  # lo cambiaste en el PC: no se pisa
                            else:
                                os.replace(temporal, final)
                        except OSError as e:
                            print(f"no se pudo guardar {ruta} ({e}); se intenta la próxima vez")
                            continue
                        estado[ruta] = {"f": cambios[ruta], "h": huella}
                        n += 1
                        print(f"actualizado: {final}")
            except tarfile.ReadError as e:
                print(f"se cortó la conexión ({e}); lo que falta llega la próxima vez")
    nuevo = archivo.with_suffix(".tmp")
    nuevo.write_text(json.dumps(estado, ensure_ascii=False), "utf-8")
    os.replace(nuevo, archivo)
    return n


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    equipo, carpeta = sys.argv[1], Path(sys.argv[2])
    if sys.stdout is None:  # `pythonw`, desde la tarea de Windows: sin consola, queda escrito en un registro
        carpeta.mkdir(parents=True, exist_ok=True)
        sys.stdout = sys.stderr = open(carpeta / "recibido.log", "a", encoding="utf-8", errors="replace", buffering=1)
        print(time.strftime("%Y-%m-%d %H:%M"))
    else:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ssh = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=20", equipo]
    remoto = lambda guion: [*ssh, f"docker exec -i lince-servidor sh -c '{guion}'"]  # noqa: E731
    try:
        recibir(remoto, carpeta)
        if n := espejar(remoto, carpeta / "trabajo"):
            print(f"{n} archivos del trabajo actualizados en {carpeta / 'trabajo'}")
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as e:
        sys.exit(f"no se pudo recibir: {e}")
