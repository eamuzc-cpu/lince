"""Prueba de limpieza.py en carpetas temporales: python3 probar_limpieza.py"""
import os
import tempfile
import time
from pathlib import Path

from limpieza import DIA, limpiar

ahora = time.time()


def poner(p: Path, edad_dias: float, datos: bytes = b"x") -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(datos)
    os.utime(p, (ahora - edad_dias * DIA, ahora - edad_dias * DIA))


with tempfile.TemporaryDirectory() as t:
    r = Path(t)
    (r / "bandeja").mkdir()
    poner(r / "CLAUDE.md", 30)
    poner(r / "cerrado/notas.md", 2)
    poner(r / "cerrado/recien.md", 0)              # menos de 1 h: espera al próximo día
    poner(r / "abierto/codigo.py", 2)
    poner(r / "abierto/node_modules/x.js", 10)     # pesado viejo: se borra
    poner(r / "abierto/target/y.o", 1)             # pesado reciente: se queda
    estado = {}
    res = limpiar(r, [str(r / "abierto")], estado, ahora)
    assert res["pesado"] == [os.path.join("abierto", "node_modules")], res
    assert (r / "abierto/target/y.o").exists()
    assert (r / "bandeja/trabajo/cerrado/notas.md").exists() and not (r / "cerrado/notas.md").exists()
    assert (r / "cerrado/recien.md").exists() and res["cerradas"] == 1
    assert (r / "abierto/codigo.py").exists() and res["semana"] == 0, "sesión abierta: se queda la primera semana"
    assert (r / "CLAUDE.md").exists()
    # 8 días después la sesión sigue abierta: pasa todo menos lo tocado en 24 h y lo pesado
    poner(r / "abierto/hoy.py", 0)
    poner(r / "abierto/.git/objects/ab", 30)  # el repositorio de una sesión abierta no se desarma
    ocupado = dict(estado)
    res = limpiar(r, [str(r / "abierto")], ocupado, ahora + 8 * DIA, [str(r / "abierto")])
    assert res["semana"] == 0 and (r / "abierto/codigo.py").exists(), "con un agente trabajando no se mueve nada"
    res = limpiar(r, [str(r / "abierto")], estado, ahora + 8 * DIA)
    assert (r / "abierto/.git/objects/ab").exists(), ".git se queda en el servidor"
    assert (r / "bandeja/trabajo/abierto/codigo.py").exists() and res["semana"] == 2, res  # codigo.py y hoy.py (ya viejo)
    assert not (r / "bandeja/trabajo/abierto/target").exists(), "lo pesado no viaja: a los 8 días se borra"
    # la semana se cuenta desde el último envío
    poner(r / "abierto/nuevo.py", -7)  # fecha de 7 días adelante, «recién tocado» para el día 8
    res = limpiar(r, [str(r / "abierto")], estado, ahora + 9 * DIA)
    assert res["semana"] == 0
    # la sesión de /trabajo entera cubre todo: nada es «cerrado»
    poner(r / "suelto.txt", 2)
    res = limpiar(r, [str(r)], {}, ahora)
    assert res["cerradas"] == 0 and (r / "suelto.txt").exists()
print("limpieza bien")
