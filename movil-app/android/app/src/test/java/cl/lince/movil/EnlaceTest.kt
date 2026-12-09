package cl.lince.movil

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * `Enlace` es el límite de confianza de la app: lo que acepta termina cargado en el WebView
 * **con el puente nativo expuesto**, y lo que acepta `emparejamiento()` define a dónde se manda
 * el código de emparejamiento. Por eso estos tests verifican la lista blanca, no el parseo:
 * un falso positivo acá es ejecución de JS nativo desde un origen ajeno.
 *
 * Los casos prohibidos se agrupan para que el mensaje de fallo muestre *todas* las entradas que
 * se colaron, no solo la primera.
 */
class EnlaceTest {

    private val hex16 = "0011223344556677"
    private val hex32 = "0123456789abcdef0123456789abcdef"
    private val hex64 = "0123456789abcdef".repeat(4)
    private val base = "https://pc.red.ts.net"
    private val ruta = "/movil/emparejar"

    // ---------------------------------------------------------------- helpers

    /** Devuelve las entradas que `origen()` aceptó, con el valor que devolvió. */
    private fun aceptadasPorOrigen(entradas: List<String>): List<String> =
        entradas.mapNotNull { texto -> Enlace.origen(texto)?.let { "«$texto» -> $it" } }

    private fun aceptadasPorEmparejamiento(entradas: List<String>): List<String> =
        entradas.mapNotNull { texto -> Enlace.emparejamiento(texto)?.let { "«$texto» -> $it" } }

    private fun assertOrigenNulo(vararg entradas: String) {
        val aceptadas = aceptadasPorOrigen(entradas.toList())
        assertTrue("origen() debía devolver null para todas, pero aceptó: $aceptadas", aceptadas.isEmpty())
    }

    private fun assertEmparejamientoNulo(vararg entradas: String) {
        val aceptadas = aceptadasPorEmparejamiento(entradas.toList())
        assertTrue(
            "emparejamiento() debía devolver null para todas, pero aceptó: $aceptadas",
            aceptadas.isEmpty(),
        )
    }

    // ------------------------------------------------------------ origen: sí

    @Test
    fun `origen acepta el nombre de la tailnet tal cual`() {
        assertEquals("https://pc.red.ts.net", Enlace.origen("pc.red.ts.net"))
    }

    @Test
    fun `origen acepta https con ruta y descarta la ruta`() {
        assertEquals("https://pc.red.ts.net", Enlace.origen("https://PC.red.ts.net/movil"))
        assertEquals("https://pc.red.ts.net", Enlace.origen("https://pc.red.ts.net/"))
    }

    @Test
    fun `origen acepta el puerto 443 explicito`() {
        assertEquals("https://pc.red.ts.net", Enlace.origen("pc.red.ts.net:443"))
        assertEquals("https://pc.red.ts.net", Enlace.origen("https://pc.red.ts.net:443"))
    }

    @Test
    fun `origen normaliza esquema y host a minusculas`() {
        assertEquals("https://pc.red.ts.net", Enlace.origen("HTTPS://PC.RED.TS.NET:443/MOVIL"))
        assertEquals("https://pc.ts.net", Enlace.origen("pc.ts.net"))
    }

    @Test
    fun `origen acepta subdominios de la tailnet`() {
        assertEquals("https://a.b.c.ts.net", Enlace.origen("a.b.c.ts.net"))
        assertEquals("https://pc-red.ts.net", Enlace.origen("https://pc-red.ts.net/movil"))
    }

    @Test
    fun `origen es idempotente sobre lo que acepta`() {
        val entradas = listOf(
            "pc.red.ts.net",
            "https://PC.red.ts.net/movil",
            "pc.red.ts.net:443",
            "a.b.c.ts.net",
        )
        for (entrada in entradas) {
            val primera = Enlace.origen(entrada)
            assertNotNull("«$entrada» debería ser aceptada", primera)
            assertEquals("origen() no es idempotente con «$entrada»", primera, Enlace.origen(primera!!))
        }
    }

    // ---------------------------------------------------------- origen: no

    @Test
    fun `origen rechaza http sin tls`() {
        assertOrigenNulo(
            "http://pc.red.ts.net",
            "http://pc.red.ts.net/movil",
            "http://pc.red.ts.net:443",
        )
    }

    @Test
    fun `origen rechaza dominios ajenos`() {
        assertOrigenNulo(
            "evil.com",
            "https://evil.com",
            "evil.com/movil",
            "pc.ts.net.evil.com",
            "https://pc.ts.net.evil.com/movil",
            "ts.net.evil.com",
            "https://ts.net.evil.com",
            "evil-ts.net",
            "https://evil-ts.net",
            "https://evil-ts.net/movil",
        )
    }

    @Test
    fun `origen rechaza dominios pagados como subdominio de la tailnet`() {
        assertOrigenNulo(
            "http://pc.red.ts.net.evil.com",
            "https://pc.red.ts.net.evil-ts.net",
            "https://pc.red.ts.net.ts.net.evil.com",
        )
    }

    @Test
    fun `origen rechaza userinfo que esconde el host real`() {
        assertOrigenNulo(
            "https://pc.ts.net@evil.com",
            "https://u@pc.red.ts.net",
            "https://pc.ts.net:443@evil.com",
            "https://evil.com@pc.red.ts.net",
        )
    }

    @Test
    fun `origen rechaza puertos distintos de 443`() {
        assertOrigenNulo(
            "https://pc.red.ts.net:8443",
            "https://pc.red.ts.net:80",
            "https://pc.red.ts.net:8080",
            "https://pc.red.ts.net:22",
            "pc.red.ts.net:8443",
            "https://pc.red.ts.net:99999",
            "https://pc.red.ts.net:443:8080",
        )
    }

    @Test
    fun `origen rechaza direcciones ip`() {
        assertOrigenNulo(
            "https://100.64.0.1",
            "100.64.0.1",
            "100.64.0.1:443",
            "https://100.64.0.1:443/movil",
            "https://192.168.1.10",
            "https://[::1]",
            "https://[fd7a:115c:a1e0::1]",
        )
    }

    @Test
    fun `origen rechaza cadenas vacias o solo espacios`() {
        assertOrigenNulo(
            "",
            " ",
            "   ",
            "\t",
            "\n",
        )
    }

    @Test
    fun `origen rechaza esquemas peligrosos`() {
        assertOrigenNulo(
            "javascript:alert(1)",
            "javascript://pc.red.ts.net/%0aalert(1)",
            "intent://pc.red.ts.net#Intent;scheme=https;end",
            "intent://evil.com/movil#Intent;end",
            "file:///data/local/tmp/payload.html",
            "data:text/html,<script>alert(1)</script>",
            "content://com.android.chrome/",
        )
    }

    @Test
    fun `origen rechaza espacios dentro de la url`() {
        assertOrigenNulo(
            "https://pc.red.ts.net /movil",
            "https://pc.red .ts.net/movil",
            " pc.red.ts.net/movil x",
            "https://pc.red.ts.net/movil x",
            "pc.red.ts.net /movil",
        )
    }

    @Test
    fun `origen rechaza barras invertidas`() {
        assertOrigenNulo(
            "pc.red.ts.net\\evil.com",
            "https://pc.red.ts.net\\movil",
            "https://pc.red.ts.net\\@evil.com",
            "https://evil.com\\@pc.red.ts.net",
            "pc.red.ts.net/movil\\@evil.com",
            "https://pc.red.ts.net\\",
        )
    }

    @Test
    fun `origen rechaza trucos de autoridad y de host`() {
        assertOrigenNulo(
            "//evil.com/movil",
            "https:///pc.red.ts.net",
            "https:/pc.red.ts.net",
            "https:pc.red.ts.net",
            "https://pc.red.ts.net.",
            "https://pc.red.ts.net..",
            "https://ts.net",
            "https://.ts.net",
            "https://pc_red.ts.net",
            "https://pc.red.ts.net;@evil.com",
            "https://pc.red.ts.net%2eevil.com",
            "https://pc.red.ts.net%E3%80%82evil.com",
            "https://pc.red.ts.net\u3002evil.com",
            "https://pc.red.ts.net\u0000.evil.com",
            "https://pc.red.ts.net\n@evil.com",
            "https://pc.red.ts.net\t/movil",
            "https://evil.com#@pc.red.ts.net",
        )
    }

    // ------------------------------------------------- emparejamiento: sí

    @Test
    fun `emparejamiento acepta la url canonica del qr`() {
        assertEquals(
            "$base$ruta?c=$hex16",
            Enlace.emparejamiento("$base$ruta?c=$hex16"),
        )
    }

    @Test
    fun `emparejamiento acepta codigos de 16 a 64 hex`() {
        for (codigo in listOf(hex16, hex32, hex64)) {
            assertEquals(
                "código de ${codigo.length} hex debería ser aceptado",
                "$base$ruta?c=$codigo",
                Enlace.emparejamiento("$base$ruta?c=$codigo"),
            )
        }
    }

    @Test
    fun `emparejamiento normaliza host en mayusculas y puerto 443`() {
        assertEquals(
            "$base$ruta?c=$hex16",
            Enlace.emparejamiento("https://PC.RED.TS.NET:443/movil/emparejar?c=$hex16"),
        )
    }

    @Test
    fun `emparejamiento acepta el host sin esquema`() {
        assertEquals(
            "$base$ruta?c=$hex16",
            Enlace.emparejamiento("pc.red.ts.net/movil/emparejar?c=$hex16"),
        )
    }

    @Test
    fun `emparejamiento devuelve siempre forma canonica`() {
        val canonica = Regex("^https://[a-z0-9-]+(\\.[a-z0-9-]+)*\\.ts\\.net/movil/emparejar\\?c=[0-9a-f]{16,64}$")
        val entradas = listOf(
            "$base$ruta?c=$hex16",
            "https://PC.RED.TS.NET:443/movil/emparejar?c=$hex64",
            "pc.red.ts.net/movil/emparejar?c=$hex32",
        )
        for (entrada in entradas) {
            val salida = Enlace.emparejamiento(entrada)
            assertNotNull("«$entrada» debería ser aceptada", salida)
            assertTrue("«$salida» no está en forma canónica", canonica.matches(salida!!))
            assertEquals("emparejamiento() no es idempotente con «$entrada»", salida, Enlace.emparejamiento(salida))
            assertEquals("el host del emparejamiento debe ser un origen aceptado", Enlace.origen(salida), Enlace.origen(entrada))
        }
    }

    // ---------------------------------------------- emparejamiento: no

    @Test
    fun `emparejamiento rechaza otra ruta`() {
        assertEmparejamientoNulo(
            "$base/movil/otra?c=$hex16",
            "$base/movil/emparejar/?c=$hex16",
            "$base/movil/emparejar/x?c=$hex16",
            "$base/movil//emparejar?c=$hex16",
            "$base/movilemparejar?c=$hex16",
            "$base/MOVIL/emparejar?c=$hex16",
            "$base/movil/../movil/emparejar?c=$hex16",
            "$base/movil/./emparejar?c=$hex16",
            "$base/?c=$hex16",
            "$base$ruta/$hex16",
        )
    }

    @Test
    fun `emparejamiento rechaza sin codigo`() {
        assertEmparejamientoNulo(
            "$base$ruta",
            "$base$ruta?",
            "$base$ruta?c=",
            "$base$ruta?c",
            "$base$ruta?= $hex16",
            "$base$ruta?code=$hex16",
            "$base$ruta?C=$hex16",
            "$base$ruta?%63=$hex16",
        )
    }

    @Test
    fun `emparejamiento rechaza codigo no hex`() {
        assertEmparejamientoNulo(
            "$base$ruta?c=zz11223344556677",
            "$base$ruta?c=00112233445566g7",
            "$base$ruta?c=00112233445566 77",
            "$base$ruta?c=00112233445566778899-011223344",
            "$base$ruta?c=+011223344556677",
            "$base$ruta?c=0011223344556677%00",
            "$base$ruta?c=${hex16}%20",
            "$base$ruta?c=${hex16};x",
            "$base$ruta?c=%300011223344556677",
        )
    }

    @Test
    fun `emparejamiento rechaza longitudes fuera de rango`() {
        assertEmparejamientoNulo(
            "$base$ruta?c=${hex16.dropLast(1)}",
            "$base$ruta?c=${"a".repeat(65)}",
            "$base$ruta?c=${"a".repeat(128)}",
        )
    }

    @Test
    fun `emparejamiento rechaza parametros extra`() {
        assertEmparejamientoNulo(
            "$base$ruta?c=$hex16&x=1",
            "$base$ruta?x=1&c=$hex16",
            "$base$ruta?c=$hex16&",
            "$base$ruta?&c=$hex16",
            "$base$ruta?c=$hex16&c=$hex16",
            "$base$ruta?c=$hex16&c=zz",
            "$base$ruta?c=$hex16&redirect=https://evil.com",
            "$base$ruta?c=$hex16&c=",
        )
    }

    @Test
    fun `emparejamiento rechaza otro dominio`() {
        assertEmparejamientoNulo(
            "https://evil.com$ruta?c=$hex16",
            "https://pc.ts.net.evil.com$ruta?c=$hex16",
            "https://ts.net.evil.com$ruta?c=$hex16",
            "https://evil-ts.net$ruta?c=$hex16",
            "evil.com$ruta?c=$hex16",
        )
    }

    @Test
    fun `emparejamiento rechaza lo mismo que origen rechaza`() {
        assertEmparejamientoNulo(
            "http://pc.red.ts.net$ruta?c=$hex16",
            "https://pc.red.ts.net:8443$ruta?c=$hex16",
            "https://u@pc.red.ts.net$ruta?c=$hex16",
            "https://pc.ts.net@evil.com$ruta?c=$hex16",
            "https://100.64.0.1$ruta?c=$hex16",
            "https://pc.red.ts.net\\$ruta?c=$hex16",
        )
    }

    @Test
    fun `emparejamiento rechaza basura y esquemas peligrosos`() {
        assertEmparejamientoNulo(
            "",
            "   ",
            "javascript:alert(1)",
            "intent://pc.red.ts.net$ruta?c=$hex16#Intent;end",
            "data:text/html,<script>alert(1)</script>",
            "https://pc.red.ts.net $ruta?c=$hex16",
        )
    }

    // ---------------------------------------------------------------- pegar y canje (v17)

    @Test
    fun pegadoAceptaLaUrlCompletaOElCodigoSoloSiSeConoceElPc() {
        assertEquals("$base$ruta?c=$hex32", Enlace.pegado("  $base$ruta?c=$hex32 \n", null))
        assertEquals("solo el código: usa el PC ya elegido", "$base$ruta?c=$hex32", Enlace.pegado(hex32, base))
        assertEquals("sin PC elegido el código solo no sirve", null, Enlace.pegado(hex32, null))
        assertEquals("código demasiado corto", null, Enlace.pegado("0011", base))
        assertEquals(null, Enlace.pegado("ZZZZZZZZZZZZZZZZ", base))
        assertEquals("otro dominio, aunque haya PC elegido", null, Enlace.pegado("https://malo.com$ruta?c=$hex32", base))
    }

    @Test
    fun elTokenSeLeeDeLaCookieDelCanje() {
        val token = "ab".repeat(32)
        assertEquals(token, Enlace.tokenDeCookie("lince_disp=$token; Path=/; Max-Age=31536000; HttpOnly; Secure; SameSite=Strict"))
        assertEquals(null, Enlace.tokenDeCookie("otra=1; Path=/"))
        assertEquals(null, Enlace.tokenDeCookie("lince_disp=corto; Path=/"))
        assertEquals(null, Enlace.tokenDeCookie(null))
    }

    @Test
    fun laCookieDelWebViewDuraUnAnoYEsCerrada() {
        val c = Enlace.cookie("ab".repeat(32))
        for (parte in listOf("Max-Age=31536000", "Secure", "HttpOnly", "SameSite=Strict", "Path=/")) assertTrue("falta $parte en $c", c.contains(parte))
    }}
