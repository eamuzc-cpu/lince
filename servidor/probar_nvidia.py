"""Prueba de agente_nvidia.py sin red: python3 probar_nvidia.py"""
import os
import tempfile
from pathlib import Path

import agente_nvidia as a

with tempfile.TemporaryDirectory() as t:
    sesion, fuera = Path(t, "sesion").resolve(), Path(t, "otra").resolve()
    sesion.mkdir()
    fuera.mkdir()
    os.chdir(sesion)
    salida = f"<<<ARCHIVO ok.py\nprint(1)\n>>>FIN\n<<<ARCHIVO {fuera}/malo.py\nx\n>>>FIN\n<<<ARCHIVO {Path.home()}/.profile\nx\n>>>FIN"
    escritos, rechazados = a.escribir(salida, [sesion, fuera, Path.home().resolve()], sesion)
    assert escritos == [str(sesion / "ok.py")], escritos
    assert len(rechazados) == 2 and not (fuera / "malo.py").exists(), rechazados
    assert a.prohibida(Path.home() / ".bashrc")


class Corte:
    """Manda un trozo de respuesta y después se corta la conexión."""
    def __enter__(self):
        return self

    def __exit__(self, *e):
        return False

    def __iter__(self):
        yield b'data: {"choices":[{"delta":{"content":"medio"}}]}\n'
        raise OSError("conexión reiniciada")


os.environ["NVIDIA_API_KEY"] = "x"
a.urllib.request.urlopen = lambda *x, **k: Corte()
a.time.sleep = lambda s: None
try:
    a.llamar(b"{}")
    raise AssertionError("una respuesta cortada no puede darse por buena")
except SystemExit as e:
    assert e.code == 1
print("nvidia bien")
