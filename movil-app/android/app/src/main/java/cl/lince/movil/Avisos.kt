package cl.lince.movil

/**
 * Lo que decide si un aviso del PC se convierte en notificación, sin Android de por medio (se prueba en `app/src/test`):
 * el troceado de las líneas SSE, la lectura del `aviso_movil` y los tres interruptores.
 *
 * El PC manda por `GET /api/eventos` (SSE) líneas `data: {…}` con
 * `{"t":"aviso_movil","tipo":"termino|fallo|aprobacion|presupuesto","titulo":…,"cuerpo":…,"ts":ms,"sesion":…,"sobre":…}`.
 */
object Avisos {
    /** Interruptores del teléfono: los escribe `LincePlugin` y los lee `AvisosService` (SharedPreferences). */
    const val PREF_ACTIVO = "avisos_activo"
    const val PREF_TERMINO = "avisos_termino"
    const val PREF_FALLO = "avisos_fallo"
    const val PREF_APROBACION = "avisos_aprobacion"
    const val PREF_PRESUPUESTO = "avisos_presupuesto"
    const val PREF_SILENCIO = "avisos_silencio"
    const val PREF_SILENCIO_DESDE = "avisos_silencio_desde"
    const val PREF_SILENCIO_HASTA = "avisos_silencio_hasta"

    /** Los tipos que la app sabe avisar; cualquier otro se ignora. */
    val TIPOS = listOf("termino", "fallo", "aprobacion", "presupuesto")

    data class Interruptores(val termino: Boolean, val fallo: Boolean, val aprobacion: Boolean, val presupuesto: Boolean) {
        fun permite(tipo: String): Boolean = when (tipo) {
            "termino" -> termino
            "fallo" -> fallo
            "aprobacion" -> aprobacion
            "presupuesto" -> presupuesto
            else -> false
        }
    }

    /** El último aviso visto (`vuelta:aid`, numerados por el PC): se le pide al PC con `?aviso_desde=` para recuperar lo perdido sin conexión. */
    const val PREF_CURSOR = "avisos_cursor"

    /** `aid` y `vuelta` los pone el PC: se compara por número, nunca por la hora del teléfono (que puede ir desfasada). */
    data class Evento(val tipo: String, val titulo: String, val cuerpo: String, val ts: Long, val sesion: String?, val vuelta: Long = 0, val aid: Long = 0, val sobre: String? = null)

    /** De qué trata un aviso. Los ids acaban en una ruta del PC: nada que no sea un id simple. */
    private val SOBRE = Regex("^(turno|presupuesto|(agente|sistema|entrega):[A-Za-z0-9_.-]{1,80})$")
    private val ID = Regex("^[A-Za-z0-9_.-]{1,80}$")

    /** Los botones de un aviso (claves de `Notas`). */
    fun botones(e: Evento): List<String> = when {
        e.sobre?.startsWith("entrega:") == true -> listOf("PREGUNTAR_APROBAR", "PREGUNTAR_RECHAZAR")
        e.sesion == null -> emptyList()
        e.sobre == "presupuesto" -> listOf("AMPLIAR", "DETENER")
        e.sobre == "turno" || e.sobre?.startsWith("agente:") == true -> listOf("RESPONDER")
        else -> emptyList()
    }

    /** La ruta y el cuerpo que pide un botón; null si no corresponde a ese aviso. Son las mismas rutas que usa la página. */
    fun pedido(accion: String, e: Evento, texto: String = ""): Pair<String, String>? {
        val sobre = e.sobre?.takeIf { SOBRE.matches(it) } ?: return null
        val sesion = e.sesion?.takeIf { ID.matches(it) }
        return when (accion) {
            "APROBAR", "RECHAZAR" -> if (!sobre.startsWith("entrega:")) null else
                "/api/movil/sistemas/${sobre.substringAfter(':')}/${accion.lowercase()}" to "{\"confirmar\":true}"
            "AMPLIAR", "DETENER" -> if (sobre != "presupuesto" || sesion == null) null else
                "/api/sesiones/$sesion/presupuesto/decidir" to "{\"seguir\":${accion == "AMPLIAR"}}"
            "RESPONDER" -> if (sesion == null || texto.isBlank()) null else
                "/api/sesiones/$sesion/mensaje" to "{\"texto\":${cadena(texto.trim().take(4000))},\"modo\":\"guiar\"}"
            else -> null
        }
    }

    /** Lo que la página abre al tocar el aviso (`leerAncla` en `ajustes.js`). */
    fun ancla(e: Evento): String? {
        val sobre = e.sobre?.takeIf { SOBRE.matches(it) } ?: return null
        return "aviso=$sobre" + e.sesion?.takeIf { ID.matches(it) }?.let { "&sesion=$it" }.orEmpty()
    }

    /** ¿La hora (0–23) cae en el horario de silencio? Puede cruzar la medianoche. */
    fun enSilencio(hora: Int, desde: Int, hasta: Int): Boolean = if (desde <= hasta) hora in desde until hasta else hora >= desde || hora < hasta

    private fun cadena(t: String): String = t.fold(StringBuilder("\"")) { b, c ->
        when {
            c == '"' || c == '\\' -> b.append('\\').append(c)
            c < ' ' -> b.append("\\u%04x".format(c.code))
            else -> b.append(c)
        }
    }.append('"').toString()

    data class Cursor(val vuelta: Long, val aid: Long) {
        override fun toString() = "$vuelta:$aid"

        companion object {
            fun leer(texto: String?): Cursor? {
                val p = texto?.split(':') ?: return null
                if (p.size != 2) return null
                return Cursor(p[0].toLongOrNull() ?: return null, p[1].toLongOrNull() ?: return null)
            }
        }
    }

    /**
     * Qué avisos ya se vieron. Un número que sube es nuevo; uno de los últimos [VENTANA] que no se vio también (dos sesiones del PC
     * pueden entregar sus avisos en otro orden que el de su número); lo más viejo, o ya visto, no. Si el PC se reinició (otra
     * `vuelta`) los números empiezan de cero. El cursor avanza aunque el interruptor del tipo esté apagado: no se reenvía.
     */
    class Memoria(inicial: Cursor?) {
        private var vuelta = inicial?.vuelta ?: 0L
        private var tope = inicial?.aid ?: 0L
        private val recientes = ArrayDeque<Long>().apply { if (inicial != null && inicial.aid > 0) addLast(inicial.aid) }

        val cursor: Cursor? get() = if (vuelta == 0L) null else Cursor(vuelta, tope)

        fun nuevo(e: Evento): Boolean {
            if (e.aid <= 0) return false // el PC siempre los numera: sin número no se sabe si ya se vio
            if (e.vuelta != vuelta) {
                vuelta = e.vuelta
                tope = 0
                recientes.clear()
            }
            if (e.aid in recientes) return false
            val esNuevo = e.aid > tope - VENTANA
            recientes.addLast(e.aid)
            while (recientes.size > 64) recientes.removeFirst()
            if (e.aid > tope) tope = e.aid
            return esNuevo
        }

        private companion object {
            const val VENTANA = 20
        }
    }

    enum class Respuesta { ABIERTO, REVOCADO, REINTENTAR }

    /**
     * Solo un 401 es «revocado» (o el token caducó). El 403 (host o ruta) y el 503 («acceso móvil apagado» en el PC) NO lo son:
     * si lo fueran, apagar el acceso un rato dejaría los avisos apagados en silencio para siempre.
     */
    fun clasificar(codigo: Int): Respuesta = when (codigo) {
        200 -> Respuesta.ABIERTO
        401 -> Respuesta.REVOCADO
        else -> Respuesta.REINTENTAR
    }

    /**
     * Corta el flujo SSE en eventos como lo haría un `EventSource`: acumula las líneas `data:` y devuelve el cuerpo
     * cuando una línea en blanco cierra el evento. `event:`, `id:`, `retry:` y los comentarios (`: keep-alive`) se
     * ignoran; varias líneas `data:` se unen con `\n`.
     */
    class Troceador(private val tope: Int = 64 * 1024) {
        private val datos = StringBuilder()
        private var hay = false

        /** Una línea del flujo (ya sin el salto) → el cuerpo del evento que acaba de cerrarse, o null. */
        fun linea(cruda: String): String? {
            val l = cruda.removeSuffix("\r")
            if (l.isEmpty()) {
                if (!hay) return null
                val cuerpo = datos.toString()
                datos.setLength(0)
                hay = false
                return cuerpo
            }
            if (l.startsWith(":")) return null // comentario; el KeepAlive del servidor llega así
            val corte = l.indexOf(':')
            val campo = if (corte < 0) l else l.substring(0, corte)
            if (campo != "data") return null
            var valor = if (corte < 0) "" else l.substring(corte + 1)
            if (valor.startsWith(" ")) valor = valor.substring(1)
            // Un flujo roto no puede llenar la memoria del teléfono.
            if (datos.length + valor.length + 1 > tope) {
                datos.setLength(0)
                hay = false
                return null
            }
            if (hay) datos.append('\n')
            datos.append(valor)
            hay = true
            return null
        }
    }

    /** El evento `aviso_movil` de un cuerpo SSE, o null si no lo es (historial, chat, etc.) o viene incompleto. */
    fun leer(crudo: String): Evento? {
        val o = Json.objeto(crudo) ?: return null
        if (o["t"] != "aviso_movil") return null
        val tipo = o["tipo"] as? String ?: return null
        if (tipo !in TIPOS) return null
        val titulo = (o["titulo"] as? String)?.trim()?.take(120) ?: return null
        if (titulo.isEmpty()) return null
        val cuerpo = (o["cuerpo"] as? String)?.take(500).orEmpty()
        val ts = when (val v = o["ts"]) {
            is Long -> v
            is Double -> v.toLong()
            else -> 0L
        }
        val numero = { clave: String -> when (val v = o[clave]) { is Long -> v; is Double -> v.toLong(); else -> 0L } }
        return Evento(tipo, titulo, cuerpo, ts, (o["sesion"] as? String)?.take(80), numero("vuelta"), numero("aid"), (o["sobre"] as? String)?.takeIf { SOBRE.matches(it) })
    }

    /** Solo se avisa si su tipo está encendido (que sea nuevo lo decide [Memoria]). */
    fun debeAvisar(e: Evento?, i: Interruptores): Boolean = e != null && i.permite(e.tipo)

    /** La cookie `lince_disp=<hex>` que guarda el WebView (`otra=1; lince_disp=…`), o null si no está o no es válida. */
    fun tokenDeCookie(cookies: String?): String? = cookies
        ?.split(';')
        ?.map { it.trim() }
        ?.firstOrNull { it.startsWith("lince_disp=") }
        ?.removePrefix("lince_disp=")
        ?.takeIf { Regex("^[0-9a-f]{32,128}$").matches(it) }

    /**
     * Lector mínimo de JSON: solo hace falta el objeto plano del evento y `app/src/test` corre sin Android, así que no
     * se usa `org.json` (en los tests es un stub que lanza).
     */
    private object Json {
        fun objeto(texto: String): Map<String, Any?>? = try {
            val p = Lector(texto)
            p.espacios()
            val v = p.valor()
            p.espacios()
            if (v is Map<*, *> && p.fin()) v.entries.associate { it.key as String to it.value } else null
        } catch (_: Exception) {
            null
        }

        private class Lector(private val s: String) {
            private var i = 0

            fun fin() = i >= s.length

            fun espacios() {
                while (i < s.length && s[i].isWhitespace()) i++
            }

            fun valor(): Any? {
                espacios()
                if (fin()) throw IllegalArgumentException("vacío")
                return when (s[i]) {
                    '{' -> objeto()
                    '[' -> lista()
                    '"' -> texto()
                    't' -> palabra("true", true)
                    'f' -> palabra("false", false)
                    'n' -> palabra("null", null)
                    '-', in '0'..'9' -> numero()
                    else -> throw IllegalArgumentException("valor")
                }
            }

            private fun <T> palabra(esperada: String, v: T): T {
                if (!s.startsWith(esperada, i)) throw IllegalArgumentException(esperada)
                i += esperada.length
                return v
            }

            private fun objeto(): Map<String, Any?> {
                val o = LinkedHashMap<String, Any?>()
                i++ // {
                espacios()
                if (i < s.length && s[i] == '}') {
                    i++
                    return o
                }
                while (true) {
                    espacios()
                    if (i >= s.length || s[i] != '"') throw IllegalArgumentException("clave")
                    val clave = texto()
                    espacios()
                    if (i >= s.length || s[i] != ':') throw IllegalArgumentException(":")
                    i++
                    o[clave] = valor()
                    espacios()
                    if (i >= s.length) throw IllegalArgumentException("objeto")
                    when (s[i]) {
                        ',' -> i++
                        '}' -> {
                            i++
                            return o
                        }
                        else -> throw IllegalArgumentException("objeto")
                    }
                }
            }

            private fun lista(): List<Any?> {
                val l = ArrayList<Any?>()
                i++ // [
                espacios()
                if (i < s.length && s[i] == ']') {
                    i++
                    return l
                }
                while (true) {
                    l.add(valor())
                    espacios()
                    if (i >= s.length) throw IllegalArgumentException("lista")
                    when (s[i]) {
                        ',' -> i++
                        ']' -> {
                            i++
                            return l
                        }
                        else -> throw IllegalArgumentException("lista")
                    }
                }
            }

            private fun texto(): String {
                val b = StringBuilder()
                i++ // "
                while (i < s.length) {
                    when (val c = s[i]) {
                        '"' -> {
                            i++
                            return b.toString()
                        }
                        '\\' -> {
                            i++
                            if (i >= s.length) throw IllegalArgumentException("escape")
                            when (val e = s[i]) {
                                '"', '\\', '/' -> b.append(e)
                                'b' -> b.append('\b')
                                'f' -> b.append('\u000C')
                                'n' -> b.append('\n')
                                'r' -> b.append('\r')
                                't' -> b.append('\t')
                                'u' -> {
                                    if (i + 4 >= s.length) throw IllegalArgumentException("u")
                                    b.append(s.substring(i + 1, i + 5).toInt(16).toChar())
                                    i += 4
                                }
                                else -> throw IllegalArgumentException("escape")
                            }
                            i++
                        }
                        else -> {
                            b.append(c)
                            i++
                        }
                    }
                }
                throw IllegalArgumentException("texto")
            }

            private fun numero(): Any {
                val desde = i
                if (s[i] == '-') i++
                while (i < s.length && (s[i].isDigit() || s[i] in ".eE+-")) i++
                val t = s.substring(desde, i)
                return if (t.contains('.') || t.contains('e') || t.contains('E')) t.toDouble() else t.toLong()
            }
        }
    }
}
