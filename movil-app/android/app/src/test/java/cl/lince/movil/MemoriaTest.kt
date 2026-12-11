package cl.lince.movil

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * `Avisos.Memoria` decide qué aviso es nuevo: el número lo pone el PC (`vuelta:aid`) y nunca se usa la hora del teléfono.
 * Un falso «nuevo» duplica una notificación; un falso «viejo» pierde la que importaba. Estos tests fijan los casos raros
 * que puede producir el servidor: reenvíos, avisos fuera de orden, un PC reiniciado (otra `vuelta`) y el cursor guardado.
 *
 * Ojo con el arranque: `recientes` empieza vacío aunque el cursor traiga un `aid` ya visto, así que ese número se vuelve
 * a considerar nuevo (la ventana de [VENTANA] es lo único que descarta lo viejo).
 */
class MemoriaTest {
    private fun evento(vuelta: Long, aid: Long) = Avisos.Evento("termino", "T", "C", 0, null, vuelta, aid)

    // ------------------------------------------------------------ sin cursor

    @Test
    fun `sin cursor el primer aviso es nuevo y el cursor queda en vuelta 5 aid 1`() {
        val m = Avisos.Memoria(null)
        assertNull("todavía no se vio nada", m.cursor)
        assertTrue(m.nuevo(evento(5, 1)))
        assertEquals(Avisos.Cursor(5, 1), m.cursor)
    }

    @Test
    fun `el mismo aviso otra vez no es nuevo y el cursor no cambia`() {
        val m = Avisos.Memoria(null)
        assertTrue(m.nuevo(evento(5, 1)))
        assertFalse(m.nuevo(evento(5, 1)))
        assertEquals(Avisos.Cursor(5, 1), m.cursor)
    }

    @Test
    fun `un aid mayor es nuevo y el cursor avanza`() {
        val m = Avisos.Memoria(null)
        assertTrue(m.nuevo(evento(5, 1)))
        assertTrue(m.nuevo(evento(5, 2)))
        assertTrue(m.nuevo(evento(5, 3)))
        assertEquals(Avisos.Cursor(5, 3), m.cursor)
    }

    // ------------------------------------------------------------- fuera de orden

    @Test
    fun `un aviso que llega después del tope pero no se vio es nuevo una vez y repetido no`() {
        val m = Avisos.Memoria(null)
        assertTrue("primero llega el 5", m.nuevo(evento(5, 5)))
        assertTrue("el 4 llega tarde y no se vio", m.nuevo(evento(5, 4)))
        assertFalse("repetido ya no", m.nuevo(evento(5, 4)))
        assertEquals("lo fuera de orden no baja el tope", Avisos.Cursor(5, 5), m.cursor)
    }

    @Test
    fun `un aid más de veinte por debajo del tope no es nuevo`() {
        val m = Avisos.Memoria(null)
        assertTrue(m.nuevo(evento(5, 25)))
        assertFalse("el 4 queda fuera de la ventana de 20", m.nuevo(evento(5, 4)))
        assertEquals(Avisos.Cursor(5, 25), m.cursor)
    }

    // ---------------------------------------------------------- cursor inicial

    @Test
    fun `con cursor vuelta 5 aid 10 el propio 10 ya se vio y el 9 dentro de la ventana todavia no`() {
        val m = Avisos.Memoria(Avisos.Cursor(5, 10))
        assertEquals(Avisos.Cursor(5, 10), m.cursor)
        assertFalse("el aid del cursor ya se vio antes de reiniciar la app", m.nuevo(evento(5, 10)))
        assertTrue("el 9 está dentro de la ventana de 20 y no se vio", m.nuevo(evento(5, 9)))
        assertFalse("el 9 ya se vio en esta corrida", m.nuevo(evento(5, 9)))
        assertEquals(Avisos.Cursor(5, 10), m.cursor)
    }

    @Test
    fun `con cursor vuelta 5 aid 10 un aid 11 es nuevo y el cursor pasa a vuelta 5 aid 11`() {
        val m = Avisos.Memoria(Avisos.Cursor(5, 10))
        assertTrue(m.nuevo(evento(5, 11)))
        assertEquals(Avisos.Cursor(5, 11), m.cursor)
    }

    @Test
    fun `otra vuelta reinicia los números aunque el tope anterior fuera 10`() {
        val m = Avisos.Memoria(Avisos.Cursor(5, 10))
        assertTrue("el PC se reinició: el 1 es nuevo", m.nuevo(evento(6, 1)))
        assertEquals(Avisos.Cursor(6, 1), m.cursor)
        assertTrue(m.nuevo(evento(6, 2)))
        assertEquals(Avisos.Cursor(6, 2), m.cursor)
        assertFalse("el 1 de la vuelta nueva ya se vio", m.nuevo(evento(6, 1)))
    }

    // -------------------------------------------------------------- casos límite

    @Test
    fun `un aid cero o negativo nunca es nuevo`() {
        val m = Avisos.Memoria(null)
        assertFalse(m.nuevo(evento(5, 0)))
        assertFalse(m.nuevo(evento(5, -1)))
        assertNull("sin aid no se sabe qué se vio: el cursor no se inventa", m.cursor)
    }

    @Test
    fun `el cursor avanza aunque quien llama decida no avisar`() {
        val m = Avisos.Memoria(null)
        assertTrue(m.nuevo(evento(5, 3)))
        // Aquí el interruptor del tipo estaba apagado y no se mostró notificación: el aviso ya no se reenvía.
        assertFalse(m.nuevo(evento(5, 3)))
        assertEquals(Avisos.Cursor(5, 3), m.cursor)
    }

    // ------------------------------------------------------------------- Cursor

    @Test
    fun `el cursor se escribe y se lee como vuelta aid`() {
        assertEquals("5:7", Avisos.Cursor(5, 7).toString())
        assertEquals(Avisos.Cursor(5, 7), Avisos.Cursor.leer("5:7"))
    }

    @Test
    fun `un cursor mal formado no se lee`() {
        for (texto in listOf(null, "", " ", "5", "5:", ":7", ", 5", "a:b", "5:7:9", "5 : 7", "5,7")) {
            assertNull("«$texto» no debería leerse como cursor", Avisos.Cursor.leer(texto))
        }
    }
}
