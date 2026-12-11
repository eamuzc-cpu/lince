package cl.lince.movil

import java.net.URI

/**
 * Límite de confianza: lo que se escribe o se lee de un QR acaba cargado en el WebView CON el puente nativo.
 * Solo se acepta HTTPS en un nombre `*.ts.net` (la tailnet), sin usuario ni puerto raro.
 */
object Enlace {
    private val NOMBRE = Regex("^[a-z0-9-]+(\\.[a-z0-9-]+)*\\.ts\\.net$")

    private fun uri(texto: String): URI? {
        val t = texto.trim()
        return try {
            val u = URI(if (t.contains("://")) t else "https://$t")
            val host = u.host?.lowercase() ?: return null
            if (u.scheme?.lowercase() != "https" || u.userInfo != null || (u.port != -1 && u.port != 443) || !NOMBRE.matches(host)) null else u
        } catch (e: Exception) {
            null
        }
    }

    /** `https://pc.tail.ts.net`, o null si no es una dirección aceptable. */
    fun origen(texto: String): String? = uri(texto)?.let { "https://${it.host.lowercase()}" }

    /** La URL del QR (`…/movil/emparejar?c=<hex>`) normalizada, o null. */
    fun emparejamiento(texto: String): String? {
        val u = uri(texto) ?: return null
        val codigo = Regex("^c=([0-9a-f]{16,64})$").find(u.rawQuery ?: "")?.groupValues?.get(1) ?: return null
        return if (u.path == "/movil/emparejar") "https://${u.host.lowercase()}/movil/emparejar?c=$codigo" else null
    }

    /** Lo pegado a mano: la URL completa del QR, o solo el código (hex) si ya se conoce el PC (`origenConocido`). */
    fun pegado(texto: String, origenConocido: String?): String? {
        emparejamiento(texto)?.let { return it }
        val t = texto.trim()
        return if (origenConocido != null && Regex("^[0-9a-f]{16,64}$").matches(t)) "$origenConocido/movil/emparejar?c=$t" else null
    }

    /** El token de la cabecera `Set-Cookie` del canje (`lince_disp=<hex>; …`), o null. */
    fun tokenDeCookie(setCookie: String?): String? =
        setCookie?.let { Regex("(?:^|[;,]\\s*)lince_disp=([0-9a-f]{32,128})(?:;|$)").find(it)?.groupValues?.get(1) }

    /** Vida de la cookie y del token: 90 días sin usar (el PC los hace caducar igual). */
    const val CADUCA_S = 90 * 24 * 3600

    /** La cookie que se le pone al WebView: 90 días, solo HTTPS y fuera del alcance del JS. */
    fun cookie(token: String) = "lince_disp=$token; Max-Age=$CADUCA_S; Path=/; Secure; HttpOnly; SameSite=Strict"

    /** ¿La página que llama al puente es del PC vinculado? Mismo origen HTTPS exacto; sin vínculo o sin página, no. */
    fun mismoOrigen(pagina: String?, vinculado: String?): Boolean {
        val a = pagina?.let { origen(it) } ?: return false
        return a == vinculado?.let { origen(it) }
    }
}
