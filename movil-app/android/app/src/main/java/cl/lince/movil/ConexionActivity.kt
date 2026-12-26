package cl.lince.movil

import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * Antes de mostrar Lince: VPN de Tailscale, el PC respondiendo, el vínculo (guardado en la app y comprobado en el PC) y ajustes.
 * Nunca es un callejón sin salida: sin vínculo siempre hay «Escanear QR» y «Pegar enlace o código»; sin PC, «Reintentar» y
 * «Vincular otro PC».
 */
class ConexionActivity : AppCompatActivity() {
    private lateinit var caja: LinearLayout
    /** Cada intento tiene su número: un sondeo viejo no pisa la pantalla nueva. */
    @Volatile private var intento = 0
    private val prefs by lazy { getSharedPreferences(PREFS, Context.MODE_PRIVATE) }
    /** APK armado con `-Servidor`: ese Lince es siempre el destino (funciona con el PC apagado). Vacío: se elige un PC. */
    private val servidor: String? by lazy { servidorDe(this) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        caja = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(dp(28), dp(56), dp(28), dp(28))
        }
        setContentView(ScrollView(this).apply {
            setBackgroundColor(FONDO)
            isFillViewport = true
            fitsSystemWindows = true
            addView(caja, MATCH_PARENT, WRAP_CONTENT)
        })
        atender(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        atender(intent)
    }

    private fun atender(i: Intent) {
        val enlace = i.getStringExtra(EMPAREJAR)
        when {
            enlace != null -> leido(enlace)
            i.getBooleanExtra(VINCULAR, false) -> vincular("Este teléfono no está vinculado con tu PC.")
            i.getBooleanExtra(AGREGAR, false) -> vincular("Escanea el QR del otro equipo: en su Lince, Configuración → App móvil → «Vincular dispositivo». El vínculo actual se guarda.")
            i.getBooleanExtra(AJUSTES, false) -> ajustes()
            else -> conectar()
        }
    }

    override fun onDestroy() {
        intento++
        super.onDestroy()
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private fun pantalla(titulo: String, detalle: String = "", cargando: Boolean = false) {
        caja.removeAllViews()
        caja.addView(ImageView(this).apply { setImageResource(R.mipmap.ic_launcher_foreground); contentDescription = "Lince" }, dp(140), dp(140))
        texto(titulo, 20f, HUESO)
        if (detalle.isNotEmpty()) texto(detalle, 15f, MUTE)
        if (cargando) caja.addView(ProgressBar(this).apply { indeterminateDrawable.setTint(AMBAR) }, LinearLayout.LayoutParams(dp(48), dp(48)).apply { topMargin = dp(24) })
    }

    private fun texto(t: String, tam: Float, color: Int) = TextView(this).apply {
        text = t
        textSize = tam
        setTextColor(color)
        gravity = Gravity.CENTER
    }.also { caja.addView(it, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(14) }) }

    private fun boton(t: String, alPulsar: () -> Unit) = Button(this).apply {
        text = t
        isAllCaps = false
        minHeight = dp(52)
        setOnClickListener { alPulsar() }
    }.also { caja.addView(it, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(12) }) }

    /** Pone a la vista lo que hizo falta para llegar aquí y decide qué sigue. `emparejar` es el enlace de un QR ya aceptado. */
    private fun conectar(emparejar: String? = null) {
        // El servidor del APK es el destino de partida; después se puede vincular y cambiar a otros equipos (el PC).
        if (prefs.getString(URL_PC, null) == null) servidor?.let { prefs.edit().putString(URL_PC, it).apply() }
        val origen = prefs.getString(URL_PC, null) ?: return bienvenida()
        if (!Tailscale.instalado(this)) {
            pantalla("Falta Tailscale", "Instálalo, inicia sesión con la misma cuenta que tu PC y vuelve.")
            boton("Abrir en Play Store") { abrirEnlace("market://details?id=com.tailscale.ipn", "https://play.google.com/store/apps/details?id=com.tailscale.ipn") }
            boton("Reintentar") { conectar(emparejar) }
            boton("Vincular otro PC") { otroPc() }
            return
        }
        pantalla(if (origen == servidor) "Conectando con el servidor…" else "Conectando con tu PC…", origen.removePrefix("https://"), cargando = true)
        boton("Ajustes") { ajustes() }
        if (!Tailscale.hayVpn(this)) Tailscale.pedir(this, Tailscale.CONECTAR)
        val mio = ++intento
        thread {
            val limite = System.currentTimeMillis() + 15_000
            var responde = false
            while (!responde && mio == intento && System.currentTimeMillis() < limite) {
                responde = ping(origen)
                if (!responde) Thread.sleep(1000)
            }
            if (mio != intento) return@thread
            if (!responde) return@thread runOnUiThread { if (mio == intento) sinRespuesta(origen, emparejar) }
            // El PC responde: se canjea el QR aquí mismo (el vínculo queda en la app) o se comprueba el que ya había.
            if (emparejar != null) canjear(mio, origen, emparejar) else comprobar(mio, origen)
        }
    }

    private fun ping(origen: String): Boolean = try {
        val c = URL("$origen/movil/ping").openConnection() as HttpURLConnection
        c.connectTimeout = 3000
        c.readTimeout = 3000
        c.instanceFollowRedirects = false
        (c.responseCode == 200).also { c.disconnect() }
    } catch (e: Exception) {
        false
    }

    /** En el hilo de red. */
    private fun canjear(mio: Int, origen: String, enlace: String) {
        val codigo = Regex("c=([0-9a-f]+)").find(enlace)?.groupValues?.get(1) ?: ""
        val r = Vinculo.canjear(origen, codigo, android.os.Build.MODEL)
        runOnUiThread {
            if (mio != intento) return@runOnUiThread
            val token = r.token
            if (token == null) return@runOnUiThread vincular(r.error ?: "No se pudo vincular.")
            Vinculo.guardar(this, token)
            Vinculo.poner(origen, token)
            abrir("$origen/movil")
        }
    }

    /** En el hilo de red: ¿hay vínculo guardado y el PC lo reconoce? */
    private fun comprobar(mio: Int, origen: String) {
        val migrado = Vinculo.leer(this) ?: cookieMigrada(origen)
        if (migrado == null) return runOnUiThread { if (mio == intento) vincular("Falta vincular este teléfono con tu PC.") }
        val estado = Vinculo.verificar(origen, migrado)
        runOnUiThread {
            if (mio != intento) return@runOnUiThread
            when (estado) {
                Vinculo.Estado.VALIDO -> {
                    Vinculo.guardar(this, migrado)
                    Vinculo.poner(origen, migrado)
                    abrir("$origen/movil")
                }
                Vinculo.Estado.REVOCADO -> {
                    Vinculo.borrar(this, origen)
                    Vinculo.quitar(this, origen)
                    vincular("Este teléfono ya no está vinculado (se quitó en el PC). Vuelve a vincularlo.")
                }
                Vinculo.Estado.SIN_RESPUESTA -> sinRespuesta(origen, null)
            }
        }
    }

    /** `CookieManager` se toca desde el hilo principal en versiones viejas de Android: se pide ahí y se espera. */
    private fun cookieMigrada(origen: String): String? {
        var r: String? = null
        val espera = java.util.concurrent.CountDownLatch(1)
        runOnUiThread { r = Vinculo.deCookie(origen); espera.countDown() }
        espera.await(2, java.util.concurrent.TimeUnit.SECONDS)
        return r
    }

    private fun sinRespuesta(origen: String, emparejar: String?) {
        if (!Tailscale.hayVpn(this)) {
            pantalla(
                "Tailscale no se conectó",
                "Déjalo como VPN siempre activa:\n\n1. Ajustes → Red e Internet → VPN\n2. Toca el engranaje de Tailscale\n3. Activa «VPN siempre activa»",
            )
            boton("Abrir ajustes de VPN") { startActivity(Intent(Settings.ACTION_VPN_SETTINGS)) }
        } else {
            if (origen == servidor) pantalla("El servidor no responde", "No responde ${origen.removePrefix("https://")}. Revisa que Tailscale esté conectado; el servidor no depende de tu PC.")
            else pantalla("Tu PC o Lince está apagado", "No responde ${origen.removePrefix("https://")}. Enciende el PC, abre Lince y comprueba que el acceso móvil esté activado.")
            if (emparejar == null && Vinculo.leer(this) != null) boton("Ver el último historial") { abrir("$origen/movil") }
        }
        boton("Reintentar conexión") { conectar(emparejar) }
        boton("Vincular otro PC") { otroPc() }
        boton("Ajustes") { ajustes() }
    }

    /** Olvida el PC y el vínculo para empezar de cero con otro. */
    private fun otroPc() {
        val origen = prefs.getString(URL_PC, null)
        Vinculo.borrar(this, origen)
        prefs.edit().remove(URL_PC).apply()
        bienvenida()
    }

    private fun bienvenida() {
        intento++
        pantalla("Vincula tu PC", "En el PC: Lince → Configuración → App móvil → «Vincular dispositivo». Después escanea el QR aquí o pega el enlace.")
        boton("Escanear QR") { escanear() }
        boton("Pegar enlace o código") { pegar() }
        boton("Escribir la dirección de mi PC") { ajustes() }
    }

    /** Hay PC guardado pero falta (o se perdió) el vínculo. */
    private fun vincular(motivo: String) {
        intento++
        val origen = prefs.getString(URL_PC, null)
        pantalla("Vincula este teléfono", motivo)
        boton("Escanear QR") { escanear() }
        boton("Pegar enlace o código") { pegar() }
        if (origen != null) boton("Reintentar conexión") { conectar() }
        boton("Vincular otro PC") { otroPc() }
    }

    private fun ajustes() {
        intento++
        pantalla("Ajustes")
        val direccion = EditText(this).apply {
            hint = "pc.tuynet.ts.net"
            setText(prefs.getString(URL_PC, "")?.removePrefix("https://"))
            setTextColor(HUESO)
            setHintTextColor(MUTE)
            isSingleLine = true
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
            contentDescription = "Dirección de tu PC en Tailscale"
        }
        caja.addView(direccion, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(16) })
        val cortar = Switch(this).apply {
            text = "Desconectar Tailscale al cerrar la app"
            setTextColor(HUESO)
            minHeight = dp(52)
            isChecked = prefs.getBoolean(CORTAR, false)
            setOnCheckedChangeListener { _, v -> prefs.edit().putBoolean(CORTAR, v).apply() }
        }
        caja.addView(cortar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(8) })
        boton("Guardar y conectar") {
            val o = Enlace.origen(direccion.text.toString())
            if (o == null) {
                direccion.error = "Debe ser el nombre *.ts.net de tu PC"
            } else {
                if (o != prefs.getString(URL_PC, null)) Vinculo.borrar(this, prefs.getString(URL_PC, null)) // otro PC: otro vínculo
                prefs.edit().putString(URL_PC, o).apply()
                conectar()
            }
        }
        boton("Escanear QR") { escanear() }
        boton("Pegar enlace o código") { pegar() }
        boton("Vincular otro PC") { otroPc() }
    }

    private fun escanear() {
        val opciones = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
        GmsBarcodeScanning.getClient(this, opciones).startScan()
            .addOnSuccessListener { codigo -> leido(codigo.rawValue ?: "") }
            .addOnFailureListener { e -> aviso("No se pudo abrir el escáner (${e.localizedMessage}). Puedes usar «Pegar enlace o código».") }
    }

    private fun pegar() {
        val campo = EditText(this).apply {
            hint = "https://pc.…ts.net/movil/emparejar?c=…"
            isSingleLine = true
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
        }
        val pegado = (getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).primaryClip?.getItemAt(0)?.text?.toString()
        if (pegado != null && Enlace.pegado(pegado, prefs.getString(URL_PC, null)) != null) campo.setText(pegado) // lo copiado ya es el enlace
        AlertDialog.Builder(this)
            .setTitle("Pegar enlace o código")
            .setMessage("El enlace completo del QR, o solo el código si ya elegiste tu PC.")
            .setView(campo)
            .setPositiveButton("Continuar") { _, _ -> leido(campo.text.toString()) }
            .setNegativeButton("Cancelar", null)
            .show()
    }

    /** QR escaneado, enlace pegado o enlace abierto desde fuera de la app: se confirma el PC antes de mandarle nada. */
    private fun leido(texto: String) {
        val url = Enlace.pegado(texto, prefs.getString(URL_PC, null)) ?: return aviso("Ese QR o enlace no es de Lince.")
        val origen = Enlace.origen(url) ?: return aviso("Ese QR o enlace no es de Lince.")
        if (origen == servidor) { prefs.edit().putString(URL_PC, origen).apply(); return conectar(url) } // el servidor ya viene en la app: no hay nada que confirmar
        AlertDialog.Builder(this)
            .setTitle("Vincular con este PC")
            .setMessage("${origen.removePrefix("https://")}\n\nContinúa solo si es el nombre de TU PC.")
            .setPositiveButton("Vincular") { _, _ ->
                if (origen != prefs.getString(URL_PC, null)) Vinculo.borrar(this, prefs.getString(URL_PC, null))
                prefs.edit().putString(URL_PC, origen).apply()
                conectar(url)
            }
            .setNegativeButton("Cancelar") { _, _ -> if (prefs.getString(URL_PC, null) == null) bienvenida() else conectar() }
            .show()
    }

    private fun aviso(t: String) {
        AlertDialog.Builder(this).setMessage(t).setPositiveButton("Entendido", null).show()
    }

    private fun abrirEnlace(preferido: String, otro: String) {
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(preferido)))
        } catch (e: Exception) {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(otro)))
        }
    }

    private fun abrir(url: String) {
        MainActivity.reabriendo = true
        startActivity(
            Intent(this, MainActivity::class.java).putExtra(MainActivity.ABRIR, intent.getStringExtra(ATAJO)?.takeIf { it in ATAJOS }?.let { "$url#ir=$it" } ?: url)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK),
        )
        finish()
    }

    companion object {
        const val PREFS = "lince"
        const val URL_PC = "url"
        const val CORTAR = "desconectar_al_cerrar"
        const val AJUSTES = "ajustes"
        /** Enlace `…/movil/emparejar?c=…` abierto desde fuera (App Links o el botón «Abrir en la app» de la página). */
        const val EMPAREJAR = "emparejar"
        /** Pedir vincular de nuevo (lo llama la página «sin vincular» dentro de la app). */
        const val VINCULAR = "vincular"
        /** Vincular otro equipo sin olvidar el actual (lo pide la página, en Sesiones → Equipos). */
        const val AGREGAR = "agregar"

        /** El Lince del servidor con el que se armó el APK (`-Servidor`), o null. */
        fun servidorDe(c: Context): String? = runCatching {
            c.packageManager.getApplicationInfo(c.packageName, android.content.pm.PackageManager.GET_META_DATA).metaData?.getString("lince.servidor")
        }.getOrNull()?.let { Enlace.origen(it) }
        /** Atajo del lanzador (res/xml/shortcuts.xml). Solo estas tres pestañas; la página vuelve a validarlo. */
        const val ATAJO = "atajo"
        val ATAJOS = setOf("orden", "codigo", "agentes")
        private val FONDO = Color.parseColor("#0B0D0E")
        private val HUESO = Color.parseColor("#EAE6DF")
        private val MUTE = Color.parseColor("#8E999C")
        private val AMBAR = Color.parseColor("#E59A38")
    }
}
