package cl.lince.movil

import org.junit.Assert.assertEquals
import org.junit.Test

/** Los equipos vinculados salen de las claves `token@<origen>`: solo orígenes HTTPS de la tailnet, sin repetir. */
class EquiposTest {

    @Test
    fun `lista solo las ranuras con un origen valido`() {
        val claves = listOf(
            "url", "token_cifrado", "avisos_cursor",
            "token@https://pc.red.ts.net",
            "token@https://lince-servidor.red.ts.net",
            "token@https://PC.red.ts.net", // el mismo, con mayúsculas
            "token@http://otro.red.ts.net", // sin HTTPS
            "token@https://ajeno.example.com", // fuera de la tailnet
        )
        assertEquals(listOf("https://lince-servidor.red.ts.net", "https://pc.red.ts.net"), Equipos.de(claves))
    }

    @Test
    fun `el del APK se llama Servidor y los demas por su nombre corto`() {
        val srv = "https://lince-servidor.red.ts.net"
        assertEquals("Servidor", Equipos.nombre(srv, srv))
        assertEquals("pc", Equipos.nombre("https://pc.red.ts.net", srv))
        assertEquals("pc", Equipos.nombre("https://pc.red.ts.net", null))
    }

    @Test
    fun `desvincular sigue borrando lo del equipo activo`() {
        assertEquals(listOf(Vinculo.CLAVE, ConexionActivity.URL_PC, Avisos.PREF_CURSOR), Olvido.CLAVES)
    }
}
