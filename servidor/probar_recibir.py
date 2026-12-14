"""Prueba de `recibir.py` con una bandeja de mentira en este equipo: python3 probar_recibir.py (Linux o WSL)."""
import os
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from recibir import en_windows, espejar, guiones, guiones_espejo, recibir

assert not any("'" in g for g in (*guiones("/x"), *guiones_espejo("/x")))
for mala, buena in {
    "./a/b:c.txt": "a/b_c.txt", "./../../x": "_/_/x", "/etc/passwd": "etc/passwd", "./C:\\x": "C__x",
    "./con.txt": "_con.txt", "./fin. ": "fin", "./año/ñandú.md": "año/ñandú.md",
}.items():
    assert en_windows(mala) == Path(buena), (mala, en_windows(mala))


def local(guion: str) -> list[str]:
    return ["sh", "-c", guion]


with tempfile.TemporaryDirectory() as t:
    bandeja, pc = Path(t, "bandeja"), Path(t, "pc")
    (bandeja / "sub dir").mkdir(parents=True)
    ayer = time.time() - 86400

    def dejar(nombre: str, datos: bytes, viejo: bool = True) -> Path:
        p = bandeja / nombre
        p.write_bytes(datos)
        if viejo:
            os.utime(p, (ayer, ayer))
        return p

    grande = os.urandom(3 << 20)
    dejar("sub dir/ñandú $(x) & grande.bin", grande)
    dejar("nota.md", b"del servidor")
    dejar("vacio.txt", b"")
    reciente = dejar("escribiendo.txt", b"a medias", viejo=False)
    pc.mkdir()
    (pc / "nota.md").write_bytes(b"del PC")

    assert recibir(local, pc, bandeja.as_posix()) == 3
    assert (pc / "sub dir/ñandú $(x) & grande.bin").read_bytes() == grande
    assert (pc / "nota.md").read_bytes() == b"del PC", "nunca se pisa lo del PC"
    assert [p.read_bytes() for p in pc.glob("nota (servidor *.md")] == [b"del servidor"]
    assert reciente.exists() and not (pc / "escribiendo.txt").exists(), "lo reciente espera"
    assert [p.name for p in bandeja.rglob("*") if p.is_file()] == ["escribiendo.txt"], "lo entregado se borra allá"
    assert not list(pc.glob(".recibiendo-*"))

    # Se cortó antes de borrar: la segunda vez no se duplica, y entonces sí se borra.
    dejar("vacio.txt", b"")
    assert recibir(local, pc, bandeja.as_posix()) == 1
    assert len(list(pc.glob("vacio*"))) == 1 and not (bandeja / "vacio.txt").exists()
    # Si el envío falla a mitad, nada se borra.
    dejar("otro.txt", b"123")
    assert recibir(lambda g: local("exit 0" if "tar " in g else g), pc, bandeja.as_posix()) == 0
    assert (bandeja / "otro.txt").exists()
print("bien")
# Espejo: todo el trabajo llega, solo lo cambiado viaja, nada se borra y lo editado en el PC no se pisa.
with tempfile.TemporaryDirectory() as t:
    srv, pc = Path(t, "trabajo"), Path(t, "pc")
    ayer = time.time() - 86400

    def poner(nombre: str, datos: bytes, viejo: bool = True) -> None:
        p = srv / nombre
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(datos)
        if viejo:
            os.utime(p, (ayer, ayer))

    poner("web/index.html", b"v1")
    poner("notas/ñandú & $(x).md", b"hola")
    poner("web/node_modules/x.js", b"pesado")
    poner("bandeja/va-aparte.txt", b"bandeja")
    poner("a-medias.txt", b"...", viejo=False)
    assert espejar(local, pc, srv.as_posix()) == 2
    assert (pc / "web/index.html").read_bytes() == b"v1" and (pc / "notas/ñandú & $(x).md").exists()
    assert not (pc / "web/node_modules").exists() and not (pc / "bandeja").exists() and not (pc / "a-medias.txt").exists()
    assert (srv / "web/index.html").exists(), "el espejo no borra en el servidor"
    assert espejar(local, pc, srv.as_posix()) == 0, "sin cambios no viaja nada"
    poner("web/index.html", b"v2")
    os.utime(srv / "web/index.html", (ayer + 60, ayer + 60))
    assert espejar(local, pc, srv.as_posix()) == 1 and (pc / "web/index.html").read_bytes() == b"v2"
    (pc / "web/index.html").write_bytes(b"lo edite en el PC")
    poner("web/index.html", b"v3")
    os.utime(srv / "web/index.html", (ayer + 120, ayer + 120))
    assert espejar(local, pc, srv.as_posix()) == 1
    assert (pc / "web/index.html").read_bytes() == b"lo edite en el PC", "no se pisa lo editado en el PC"
    assert [p.read_bytes() for p in (pc / "web").glob("index (servidor *.html")] == [b"v3"]
print("espejo bien")