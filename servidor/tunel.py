"""Puente del túnel SSH: un socket en /run/tunel (solo lo ve root del servidor) que lleva a Lince (127.0.0.1:7878).
El PC hace `ssh -L 127.0.0.1:7880:/srv/lince/tunel/lince.sock` y abre el Lince del servidor completo, con 3D."""
import asyncio
import os

SOCKET = "/run/tunel/lince.sock"


async def pasar(a: asyncio.StreamReader, b: asyncio.StreamWriter) -> None:
    try:
        while datos := await a.read(65536):
            b.write(datos)
            await b.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        b.close()


async def atender(r: asyncio.StreamReader, w: asyncio.StreamWriter) -> None:
    try:
        r2, w2 = await asyncio.open_connection("127.0.0.1", 7878)
    except OSError:
        w.close()
        return
    await asyncio.gather(pasar(r, w2), pasar(r2, w))


async def main() -> None:
    if os.path.exists(SOCKET):
        os.unlink(SOCKET)
    servidor = await asyncio.start_unix_server(atender, SOCKET)
    os.chmod(SOCKET, 0o600)
    async with servidor:
        await servidor.serve_forever()


if __name__ == "__main__":
    asyncio.run(main())