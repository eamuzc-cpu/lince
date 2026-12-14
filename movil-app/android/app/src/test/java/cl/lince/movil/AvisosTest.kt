package cl.lince.movil

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * `Avisos` decide qué termina en una notificación con el teléfono cerrado: un fallo acá es un aviso de más (molesto)
 * o uno de menos (el que importaba). Por eso los tests cubren el troceado del SSE, el JSON del evento y los
 * interruptores, con los mismos casos raros que puede mandar el servidor.
 */
class AvisosTest {
    private val abiertos = Avisos.Interruptores(termino = true, fallo = true, aprobacion = true, presupuesto = true)
    private val cerrados = Avisos.Interruptores(termino = false, fallo = false, aprobacion = false, presupuesto = false)

    private fun aviso(tipo: String, ts: Long = 1_000) = Avisos.Evento(tipo, "Título", "Cuerpo", ts, null)

    /** Pasa las líneas por un troceador nuevo y devuelve los cuerpos cerrados. */
    private fun trocear(vararg lineas: String): List<String> {
        val t = Avisos.Troceador()
        return lineas.mapNotNull { t.linea(it) }
    }

    // ---------------------------------------------------------------- SSE

    @Test
    fun `el troceador entrega un cuerpo por cada linea en blanco`() {
        assertEquals(listOf("{\"a\":1}", "{\"b\":2}"), trocear("data: {\"a\":1}", "", "data: {\"b\":2}", ""))
    }

    @Test
    fun `varias lineas data se unen con salto de linea`() {
        assertEquals(listOf("uno\ndos"), trocear("data: uno", "data:dos", ""))
    }

    @Test
    fun `los comentarios y los campos que no son data se ignoran`() {
        assertEquals(listOf("{}"), trocear(": keep-alive", "event: mensaje", "id: 7", "retry: 5000", "data: {}", ""))
    }

    @Test
    fun `sin data no hay evento`() {
        assertEquals(emptyList<String>(), trocear("", "", ": ping", ""))
    }

    @Test
    fun `el CR de CRLF no queda en el cuerpo`() {
        assertEquals(listOf("hola"), trocear("data: hola\r", "\r"))
    }

    @Test
    fun `data sin espacio vale y data sin valor es vacio`() {
        assertEquals(listOf("x"), trocear("data:x", ""))
        assertEquals(listOf(""), trocear("data:", ""))
    }

    @Test
    fun `un evento enorme se descarta y el flujo sigue`() {
        val t = Avisos.Troceador(tope = 64)
        assertNull(t.linea("data: " + "a".repeat(100)))
        assertNull(t.linea(""))
        assertNull(t.linea("data: ok"))
        assertEquals("ok", t.linea(""))
    }

    // -------------------------------------------------------------- evento

    @Test
    fun `leer acepta el aviso_movil completo`() {
        val crudo = """{"t":"aviso_movil","tipo":"termino","titulo":"Terminó","cuerpo":"Listo","ts":1700,"sesion":"s1"}"""
        assertEquals(Avisos.Evento("termino", "Terminó", "Listo", 1700, "s1"), Avisos.leer(crudo))
    }

    @Test
    fun `leer ignora los demás eventos del SSE`() {
        assertNull(Avisos.leer("""{"t":"chat","sesion":"s1","texto":"hola","ts":1700}"""))
        assertNull(Avisos.leer("""{"t":"historial","completo":true,"ts":0}"""))
        assertNull(Avisos.leer("""{"t":"estado","agente":"director","estado":"pensando"}"""))
    }

    @Test
    fun `leer rechaza avisos sin titulo, sin tipo o con un tipo que no conoce`() {
        assertNull(Avisos.leer("""{"t":"aviso_movil","tipo":"otro","titulo":"x","ts":1}"""))
        assertNull(Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","ts":1}"""))
        assertNull(Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"   ","ts":1}"""))
        assertNull(Avisos.leer("""{"t":"aviso_movil","titulo":"x","ts":1}"""))
    }

    @Test
    fun `leer no se cae con basura`() {
        for (crudo in listOf("", " ", "{", "}", "null", "[]", "\"texto\"", "{'t':'aviso_movil'}", """{"t":""", "{\"a\":NaN}")) {
            assertNull("«$crudo» no debería producir un aviso", Avisos.leer(crudo))
        }
    }

    @Test
    fun `leer respeta los escapes, los anidados y las claves de más`() {
        val crudo = """{"extra":{"a":[1,2]},"t":"aviso_movil","tipo":"fallo","titulo":"A \"B\" \u00e1","cuerpo":"linea\n2","ts":42}"""
        val e = Avisos.leer(crudo)
        assertEquals("A \"B\" á", e!!.titulo)
        assertEquals("linea\n2", e.cuerpo)
        assertEquals(42L, e.ts)
        assertNull(e.sesion)
    }

    @Test
    fun `un ts decimal se trunca y uno ausente no inventa la hora`() {
        assertEquals(7L, Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x","ts":7.9}""")!!.ts)
        assertEquals(0L, Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x"}""")!!.ts)
    }

    @Test
    fun `el titulo y el cuerpo se recortan`() {
        val e = Avisos.leer("""{"t":"aviso_movil","tipo":"termino","titulo":"${"t".repeat(400)}","cuerpo":"${"c".repeat(900)}","ts":1}""")!!
        assertEquals(120, e.titulo.length)
        assertEquals(500, e.cuerpo.length)
    }

    @Test
    fun `leer lee vuelta y aid numericos y los deja en cero si faltan`() {
        val entero = Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x","vuelta":5,"aid":12}""")!!
        assertEquals(5L, entero.vuelta)
        assertEquals(12L, entero.aid)
        val decimal = Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x","vuelta":5.9,"aid":12.0}""")!!
        assertEquals("un Double se trunca", 5L, decimal.vuelta)
        assertEquals("un Double se trunca", 12L, decimal.aid)
        val sinNumero = Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x"}""")!!
        assertEquals(0L, sinNumero.vuelta)
        assertEquals(0L, sinNumero.aid)
        val basura = Avisos.leer("""{"t":"aviso_movil","tipo":"fallo","titulo":"x","vuelta":"5","aid":null}""")!!
        assertEquals("un texto no es un número", 0L, basura.vuelta)
        assertEquals(0L, basura.aid)
    }

    // --------------------------------------------------------- interruptores

    @Test
    fun `sin evento no hay aviso`() {
        assertFalse(Avisos.debeAvisar(null, abiertos))
    }

    @Test
    fun `cada tipo respeta su interruptor`() {
        val soloTermino = Avisos.Interruptores(termino = true, fallo = false, aprobacion = false, presupuesto = false)
        assertTrue(Avisos.debeAvisar(aviso("termino"), soloTermino))
        assertFalse(Avisos.debeAvisar(aviso("fallo"), soloTermino))
        assertFalse(Avisos.debeAvisar(aviso("aprobacion"), soloTermino))
        assertFalse(Avisos.debeAvisar(aviso("termino"), cerrados))
        assertFalse("un tipo desconocido no se avisa nunca", Avisos.debeAvisar(aviso("otro"), abiertos))
    }

    // ---------------------------------------------------------- cookie

    @Test
    fun `la cookie del WebView da el token del dispositivo`() {
        val token = "ab".repeat(32)
        assertEquals(token, Avisos.tokenDeCookie("otra=1; lince_disp=$token; x=2"))
        assertEquals(token, Avisos.tokenDeCookie("lince_disp=$token"))
        assertNull(Avisos.tokenDeCookie("lince_disp=corta"))
        assertNull(Avisos.tokenDeCookie("lince_disp=zz" + "a".repeat(40)))
        assertNull(Avisos.tokenDeCookie("otra=1"))
        assertNull(Avisos.tokenDeCookie(""))
        assertNull(Avisos.tokenDeCookie(null))
    }

    // --------------------------------------------------------- botones y silencio
    private fun sobre(s: String?, sesion: String? = "s1") = Avisos.Evento("aprobacion", "T", "C", 1, sesion, sobre = s)

    @Test
    fun cadaAvisoSoloPideLoSuyo() {
        assertEquals("/api/movil/sistemas/ab12/aprobar" to "{\"confirmar\":true}", Avisos.pedido("APROBAR", sobre("entrega:ab12")))
        assertEquals("/api/sesiones/s1/presupuesto/decidir" to "{\"seguir\":false}", Avisos.pedido("DETENER", sobre("presupuesto")))
        assertEquals("/api/sesiones/s1/mensaje" to "{\"texto\":\"di \\\"hola\\\"\\u000aya\",\"modo\":\"guiar\"}", Avisos.pedido("RESPONDER", sobre("turno"), " di \"hola\"\nya "))
        assertEquals(null, Avisos.pedido("APROBAR", sobre("sistema:ab12"))) // sin entrega por decidir
        assertEquals(null, Avisos.pedido("APROBAR", sobre("entrega:../x")))
        assertEquals(null, Avisos.pedido("RESPONDER", sobre("turno", "../x"), "hola"))
        assertEquals(null, Avisos.pedido("RESPONDER", sobre("turno"), "  "))
        assertEquals(listOf("PREGUNTAR_APROBAR", "PREGUNTAR_RECHAZAR"), Avisos.botones(sobre("entrega:ab12")))
        assertEquals(emptyList<String>(), Avisos.botones(sobre(null)))
        assertEquals("aviso=agente:revisor&sesion=s1", Avisos.ancla(sobre("agente:revisor")))
    }

    @Test
    fun elSilencioCruzaLaMedianoche() {
        assertEquals(listOf(0, 7, 22, 23), (0..23).filter { Avisos.enSilencio(it, 22, 8) }.filter { it in listOf(0, 7, 8, 12, 21, 22, 23) })
        assertEquals(listOf(13, 14), (0..23).filter { Avisos.enSilencio(it, 13, 15) })
        assertEquals(emptyList<Int>(), (0..23).filter { Avisos.enSilencio(it, 9, 9) })
    }
}
