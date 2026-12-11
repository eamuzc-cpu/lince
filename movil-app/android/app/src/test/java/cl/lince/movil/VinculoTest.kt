package cl.lince.movil

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * El vínculo teléfono↔PC: cuándo un código de respuesta revoca el token, qué borra «Desvincular», qué página puede usar el
 * puente nativo y cuánto dura la cookie del WebView. Un error acá deja el teléfono vinculado a un origen ajeno o apaga los
 * avisos en silencio.
 */
class VinculoTest {

    // ------------------------------------------------------------- clasificar

    @Test
    fun `el 200 está abierto y el 401 revoca`() {
        assertEquals(Avisos.Respuesta.ABIERTO, Avisos.clasificar(200))
        assertEquals(Avisos.Respuesta.REVOCADO, Avisos.clasificar(401))
    }

    @Test
    fun `el 403 y el 503 se reintentan y no revocan el vínculo`() {
        // El 403 es host o ruta y el 503 es «acceso móvil apagado» en el PC: si revocaran, apagar el acceso un rato
        // dejaría los avisos apagados para siempre.
        val codigos = listOf(403, 503, 500, 404, 429, 0)
        val revocados = codigos.filter { Avisos.clasificar(it) == Avisos.Respuesta.REVOCADO }
        assertTrue("ninguno de $codigos debe revocar, pero revocan: $revocados", revocados.isEmpty())
        for (codigo in codigos) {
            assertEquals("el $codigo debe reintentarse", Avisos.Respuesta.REINTENTAR, Avisos.clasificar(codigo))
        }
    }

    // ----------------------------------------------------------------- olvido

    @Test
    fun `desvincular borra el token, la dirección del PC y el cursor de avisos`() {
        for (clave in listOf(Vinculo.CLAVE, ConexionActivity.URL_PC, Avisos.PREF_CURSOR)) {
            assertTrue("falta «$clave» en Olvido.CLAVES: ${Olvido.CLAVES}", clave in Olvido.CLAVES)
        }
    }

    @Test
    fun `Olvido no repite claves`() {
        val repetidas = Olvido.CLAVES.groupingBy { it }.eachCount().filterValues { it > 1 }
        assertTrue("claves repetidas: $repetidas", repetidas.isEmpty())
    }

    // ------------------------------------------------------------ mismoOrigen

    @Test
    fun `la página del PC vinculado puede usar el puente`() {
        assertTrue(Enlace.mismoOrigen("https://pc.tail.ts.net/movil", "https://pc.tail.ts.net"))
        assertTrue("el host en mayúsculas es el mismo", Enlace.mismoOrigen("https://PC.TAIL.TS.NET/movil", "https://pc.tail.ts.net"))
        assertTrue("el puerto 443 explícito es el mismo origen", Enlace.mismoOrigen("https://pc.tail.ts.net:443/movil", "pc.tail.ts.net"))
    }

    @Test
    fun `otro host no puede usar el puente`() {
        assertFalse(Enlace.mismoOrigen("https://otro.tail.ts.net/movil", "https://pc.tail.ts.net"))
        assertFalse("un host ajeno a la tailnet tampoco", Enlace.mismoOrigen("https://pc.evil.com/movil", "https://pc.tail.ts.net"))
    }

    @Test
    fun `sin página o sin vínculo no se abre el puente`() {
        assertFalse(Enlace.mismoOrigen(null, "https://pc.tail.ts.net"))
        assertFalse(Enlace.mismoOrigen("https://pc.tail.ts.net/movil", null))
        assertFalse(Enlace.mismoOrigen(null, null))
    }

    @Test
    fun `una página insegura o con otro puerto no se acepta`() {
        assertFalse("sin TLS no", Enlace.mismoOrigen("http://pc.tail.ts.net/movil", "https://pc.tail.ts.net"))
        assertFalse("otro puerto no", Enlace.mismoOrigen("https://pc.tail.ts.net:8443/movil", "https://pc.tail.ts.net"))
    }

    // ---------------------------------------------------------------- cookie

    @Test
    fun `la cookie del WebView dura noventa días`() {
        assertEquals(7_776_000L, Enlace.CADUCA_S.toLong())
        val c = Enlace.cookie("ab".repeat(32))
        assertTrue("falta Max-Age=7776000 en $c", c.contains("Max-Age=7776000"))
    }
}
