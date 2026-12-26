package cl.lince.movil

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.webkit.CookieManager
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * El vínculo con el PC vive AQUÍ y no solo en la cookie del WebView: el token del dispositivo se guarda cifrado con una clave
 * del Keystore de Android y se vuelve a poner en el WebView en cada arranque. Así sobrevive a que Android limpie la cookie,
 * y se puede saber (sin cargar la página) si el PC lo revocó.
 */
object Vinculo {
    enum class Estado { VALIDO, REVOCADO, SIN_RESPUESTA }

    class Canje(val token: String?, val error: String?)

    private const val ALIAS = "lince_token"
    internal const val CLAVE = "token_cifrado"
    internal const val RANURA = Equipos.RANURA

    private fun clave(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        g.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build(),
        )
        return g.generateKey()
    }

    private fun prefs(c: Context) = c.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE)

    private fun cifrar(token: String): String? = try {
        val cif = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, clave()) }
        Base64.encodeToString(cif.iv + cif.doFinal(token.toByteArray()), Base64.NO_WRAP)
    } catch (_: Exception) {
        null
    }

    private fun descifrar(texto: String?): String? = try {
        val dato = Base64.decode(texto ?: return null, Base64.NO_WRAP)
        val cif = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, clave(), GCMParameterSpec(128, dato, 0, 12)) }
        String(cif.doFinal(dato, 12, dato.size - 12))
    } catch (_: Exception) {
        null
    }

    /**
     * Guarda el token cifrado del equipo activo y una copia en la ranura de ese equipo (PC, servidor…), para volver a él
     * sin escanear otra vez. Si el Keystore falla no se guarda nada: queda la cookie del WebView.
     */
    fun guardar(c: Context, token: String) {
        val cif = cifrar(token) ?: return
        val e = prefs(c).edit().putString(CLAVE, cif)
        prefs(c).getString(ConexionActivity.URL_PC, null)?.let { Enlace.origen(it) }?.let { e.putString(RANURA + it, cif) }
        e.apply()
    }

    fun leer(c: Context): String? = descifrar(prefs(c).getString(CLAVE, null))

    /** Los equipos con vínculo guardado, como origen `https://…ts.net`. */
    fun equipos(c: Context): List<String> = Equipos.de(prefs(c).all.keys)

    /** Pasa a otro equipo ya vinculado: su token vuelve a ser el activo. `false` si no hay vínculo guardado para él. */
    fun cambiar(c: Context, origen: String): Boolean {
        val cif = prefs(c).getString(RANURA + origen, null)?.takeIf { descifrar(it) != null } ?: return false
        prefs(c).edit().putString(ConexionActivity.URL_PC, origen).putString(CLAVE, cif).remove(Avisos.PREF_CURSOR).apply()
        return true
    }

    /** Ese equipo quitó el vínculo (o se desvinculó aquí): se borra su ranura. */
    fun quitar(c: Context, origen: String?) {
        if (origen != null) prefs(c).edit().remove(RANURA + (Enlace.origen(origen) ?: origen)).apply()
    }

    /** Olvida el vínculo: el token guardado y la cookie del WebView (para que el servidor ya no lo vea). */
    fun borrar(c: Context, origen: String?) {
        prefs(c).edit().remove(CLAVE).apply()
        if (origen != null) {
            CookieManager.getInstance().setCookie(origen, "lince_disp=; Max-Age=0; Path=/; Secure; HttpOnly")
            CookieManager.getInstance().flush()
        }
    }

    /**
     * «Desvincular» de verdad: la copia nativa se borra entera (token cifrado, dirección del PC, cursor de avisos y el interruptor
     * de avisos) y también la cookie. Sin esto, al abrir de nuevo `MainActivity` volvería a poner la cookie revocada.
     */
    fun olvidar(c: Context) {
        val p = prefs(c)
        val origen = p.getString(ConexionActivity.URL_PC, null)
        quitar(c, origen) // solo este equipo: los demás vínculos siguen
        val e = p.edit()
        Olvido.CLAVES.forEach { e.remove(it) }
        e.putBoolean(Avisos.PREF_ACTIVO, false).apply()
        borrar(c, origen)
    }

    /** Pone el token como cookie del WebView (90 días de vida, como en el PC) y la fuerza a disco. */
    fun poner(origen: String, token: String) {
        val m = CookieManager.getInstance()
        m.setAcceptCookie(true)
        m.setCookie(origen, Enlace.cookie(token))
        m.flush()
    }

    /** Migración: el token que ya estaba solo en la cookie del WebView (versión 1.1). */
    fun deCookie(origen: String): String? =
        CookieManager.getInstance().getCookie(origen)?.split(';')?.map { it.trim() }
            ?.firstOrNull { it.startsWith("lince_disp=") }?.removePrefix("lince_disp=")?.takeIf { it.isNotEmpty() }

    /** ¿Sigue vigente en el PC? 401 = revocado o inventado; cualquier otra falla = no se pudo saber. */
    fun verificar(origen: String, token: String): Estado = try {
        val c = URL("$origen/api/movil/yo").openConnection() as HttpURLConnection
        c.connectTimeout = 4000
        c.readTimeout = 4000
        c.instanceFollowRedirects = false
        c.setRequestProperty("Cookie", "lince_disp=$token")
        val codigo = c.responseCode
        c.disconnect()
        when (codigo) {
            200 -> Estado.VALIDO
            401 -> Estado.REVOCADO
            else -> Estado.SIN_RESPUESTA
        }
    } catch (_: Exception) {
        Estado.SIN_RESPUESTA
    }

    /** Canjea el código del QR: el token llega en la cookie de la respuesta (el servidor no lo pone en el cuerpo). */
    fun canjear(origen: String, codigo: String, nombre: String): Canje = try {
        val c = URL("$origen/movil/emparejar").openConnection() as HttpURLConnection
        c.requestMethod = "POST"
        c.doOutput = true
        c.connectTimeout = 5000
        c.readTimeout = 8000
        c.instanceFollowRedirects = false
        c.setRequestProperty("Content-Type", "application/json")
        val cuerpo = """{"codigo":"$codigo","nombre":"${nombre.filter { it.isLetterOrDigit() || it == ' ' || it == '-' }.take(40)}","modelo":"${android.os.Build.MODEL.filter { it.isLetterOrDigit() || it == ' ' || it == '-' }.take(40)}"}"""
        c.outputStream.use { it.write(cuerpo.toByteArray()) }
        val estado = c.responseCode
        val token = c.headerFields["Set-Cookie"]?.firstNotNullOfOrNull { Enlace.tokenDeCookie(it) }
        val error = if (estado in 200..299) null else (c.errorStream?.bufferedReader()?.readText()?.take(200) ?: "Error $estado")
        c.disconnect()
        if (token != null) Canje(token, null) else Canje(null, error ?: "El PC no devolvió el vínculo.")
    } catch (e: Exception) {
        Canje(null, "No se pudo llegar a tu PC (${e.localizedMessage}).")
    }
}
