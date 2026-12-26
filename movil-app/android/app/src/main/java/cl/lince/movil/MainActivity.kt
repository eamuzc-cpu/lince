package cl.lince.movil

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
import android.webkit.CookieManager
import androidx.activity.OnBackPressedCallback
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import com.getcapacitor.BridgeActivity
import com.getcapacitor.CapConfig
import com.getcapacitor.JSArray
import com.getcapacitor.JSObject
import com.getcapacitor.PermissionState
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin
import com.getcapacitor.annotation.Permission
import com.getcapacitor.annotation.PermissionCallback

/** `Capacitor.Plugins.Lince` en la página. */
@CapacitorPlugin(name = "Lince", permissions = [Permission(alias = "avisos", strings = [Manifest.permission.POST_NOTIFICATIONS])])
class LincePlugin : Plugin() {
    private val proximo = AtomicInteger(0)

    /**
     * Defensa en profundidad: solo la página del PC vinculado usa el puente. Capacitor ya lo inyecta únicamente en el origen de
     * `server.url` (se quitó `allowNavigation: *.ts.net`, que también lo habilitaba para otros equipos de la tailnet).
     */
    private fun deConfianza(call: PluginCall): Boolean {
        var pagina: String? = null
        val listo = CountDownLatch(1)
        activity.runOnUiThread {
            pagina = bridge.webView.url // WebView solo se toca desde el hilo de la interfaz
            listo.countDown()
        }
        listo.await(1, TimeUnit.SECONDS)
        if (Enlace.mismoOrigen(pagina, prefs().getString(ConexionActivity.URL_PC, null))) return true
        call.reject("origen no permitido")
        return false
    }

    /** Antes de Android 13 las notificaciones no se piden. */
    @PluginMethod
    fun permisoAvisos(call: PluginCall) {
        if (!deConfianza(call)) return
        if (Build.VERSION.SDK_INT >= 33 && getPermissionState("avisos") != PermissionState.GRANTED) {
            requestPermissionForAlias("avisos", call, "trasPermiso")
        } else {
            call.resolve(JSObject().put("ok", true))
        }
    }

    @PermissionCallback
    private fun trasPermiso(call: PluginCall) {
        call.resolve(JSObject().put("ok", getPermissionState("avisos") == PermissionState.GRANTED))
    }

    /** Aviso inmediato mientras la app está abierta. */
    @PluginMethod
    fun avisar(call: PluginCall) {
        if (!deConfianza(call)) return
        val nm = context.getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel("lince", "Lince", NotificationManager.IMPORTANCE_DEFAULT))
        val abrir = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val aviso = Notification.Builder(context, "lince")
            .setSmallIcon(R.mipmap.ic_launcher_foreground)
            .setContentTitle(call.getString("titulo", "Lince"))
            .setContentText(call.getString("cuerpo", ""))
            .setAutoCancel(true)
            .setContentIntent(PendingIntent.getActivity(context, 0, abrir, PendingIntent.FLAG_IMMUTABLE))
            .build()
        nm.notify(2000 + proximo.getAndIncrement() % 1000, aviso) // un id por aviso: no se pisan. Sin permiso Android la descarta sin error
        call.resolve()
    }

    @PluginMethod
    fun ajustes(call: PluginCall) {
        if (!deConfianza(call)) return
        activity.startActivity(Intent(activity, ConexionActivity::class.java).putExtra(ConexionActivity.AJUSTES, true))
        call.resolve()
    }

    /** La página «sin vincular» (dentro de la app) pide empezar el vínculo de nuevo: se olvida el token y se abre el escáner. */
    @PluginMethod
    fun vincular(call: PluginCall) {
        if (!deConfianza(call)) return
        val o = prefs().getString(ConexionActivity.URL_PC, null)
        Vinculo.borrar(context, o)
        activity.startActivity(Intent(activity, ConexionActivity::class.java).putExtra(ConexionActivity.VINCULAR, true))
        activity.finish()
        call.resolve()
    }

    /** «Desvincular» desde la página: el PC ya borró este dispositivo; aquí se borra la copia nativa y se para el servicio de avisos. */
    @PluginMethod
    fun olvidar(call: PluginCall) {
        if (!deConfianza(call)) return
        AvisosService.detener(context)
        Vinculo.olvidar(context)
        call.resolve()
    }

    /**
     * La página recibió un 401. Puede ser un vínculo revocado, o solo que Android limpió la cookie: con la copia cifrada se
     * pregunta al PC; si de verdad lo revocó, se olvida todo; si sigue vigente, se vuelve a poner la cookie (la página recarga).
     */
    @PluginMethod
    fun comprobarVinculo(call: PluginCall) {
        if (!deConfianza(call)) return
        val o = prefs().getString(ConexionActivity.URL_PC, null)?.let { Enlace.origen(it) }
        val t = Vinculo.leer(context)
        val r = JSObject().put("revocado", false).put("restaurado", false)
        if (o == null || t == null) {
            call.resolve(r)
            return
        }
        Thread {
            when (Vinculo.verificar(o, t)) {
                Vinculo.Estado.REVOCADO -> {
                    AvisosService.detener(context)
                    Vinculo.olvidar(context)
                    r.put("revocado", true)
                }
                Vinculo.Estado.VALIDO -> {
                    Vinculo.poner(o, t)
                    r.put("restaurado", true)
                }
                Vinculo.Estado.SIN_RESPUESTA -> {}
            }
            call.resolve(r)
        }.start()
    }

    /** Equipos vinculados (PC, servidor…) para cambiar de uno a otro desde Sesiones. */
    @PluginMethod
    fun equipos(call: PluginCall) {
        if (!deConfianza(call)) return
        val actual = prefs().getString(ConexionActivity.URL_PC, null)?.let { Enlace.origen(it) }
        val srv = ConexionActivity.servidorDe(context)
        val lista = JSArray()
        Vinculo.equipos(context).forEach { o ->
            lista.put(JSObject().put("origen", o).put("nombre", Equipos.nombre(o, srv)).put("servidor", o == srv).put("activo", o == actual))
        }
        call.resolve(JSObject().put("equipos", lista))
    }

    /** Pasa a otro equipo ya vinculado: la app se reabre por la pantalla de conexión (Tailscale, ping y vínculo). */
    @PluginMethod
    fun cambiarEquipo(call: PluginCall) {
        if (!deConfianza(call)) return
        val o = call.getString("origen")?.let { Enlace.origen(it) }
        if (o == null || !Vinculo.cambiar(context, o)) return call.reject("Ese equipo no está vinculado en este teléfono.")
        AvisosService.detener(context) // los avisos siguen al equipo activo: se rearman al abrir (onResume)
        call.resolve()
        MainActivity.reabriendo = true
        activity.startActivity(Intent(activity, ConexionActivity::class.java))
        activity.finish()
    }

    /** Vincular otro equipo (escanear su QR) sin olvidar el actual. */
    @PluginMethod
    fun agregarEquipo(call: PluginCall) {
        if (!deConfianza(call)) return
        activity.startActivity(Intent(activity, ConexionActivity::class.java).putExtra(ConexionActivity.AGREGAR, true))
        call.resolve()
    }

    /** ¿Android deja a la app fuera de la optimización de batería? Sin eso, los avisos con la pantalla apagada pueden llegar tarde. */
    @PluginMethod
    fun bateria(call: PluginCall) {
        if (!deConfianza(call)) return
        val pm = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        call.resolve(JSObject().put("libre", pm.isIgnoringBatteryOptimizations(context.packageName)))
    }

    /** Abre el diálogo del sistema (con su «Permitir»): lo pide la página una sola vez y explicado. */
    @PluginMethod
    fun pedirBateria(call: PluginCall) {
        if (!deConfianza(call)) return
        try {
            activity.startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}")))
            call.resolve()
        } catch (e: Exception) {
            call.reject("no se pudo abrir el ajuste de batería")
        }
    }

    /** El «ahorro de batería» de Android no se ve desde la página: de él depende la vista automática. */
    @PluginMethod
    fun energia(call: PluginCall) {
        if (!deConfianza(call)) return
        val pm = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        call.resolve(JSObject().put("ahorro", pm.isPowerSaveMode))
    }

    /**
     * Avisos con la app cerrada: los interruptores viven en SharedPreferences (los lee `AvisosService`) y aquí
     * solo se enciende o se apaga el foreground service.
     */
    @PluginMethod
    fun avisosActivar(call: PluginCall) {
        if (!deConfianza(call)) return
        prefs()
            .edit()
            .putBoolean(Avisos.PREF_ACTIVO, true)
            .putBoolean(Avisos.PREF_TERMINO, call.getBoolean("termino", true) != false)
            .putBoolean(Avisos.PREF_FALLO, call.getBoolean("fallo", true) != false)
            .putBoolean(Avisos.PREF_APROBACION, call.getBoolean("aprobacion", true) != false)
            .putBoolean(Avisos.PREF_PRESUPUESTO, call.getBoolean("presupuesto", true) != false)
            .putBoolean(Avisos.PREF_SILENCIO, call.getBoolean("silencio", false) == true)
            .putInt(Avisos.PREF_SILENCIO_DESDE, (call.getInt("desde", 22) ?: 22).coerceIn(0, 23))
            .putInt(Avisos.PREF_SILENCIO_HASTA, (call.getInt("hasta", 8) ?: 8).coerceIn(0, 23))
            .apply()
        AvisosService.arrancar(context)
        call.resolve(estadoAvisos())
    }

    @PluginMethod
    fun avisosDesactivar(call: PluginCall) {
        if (!deConfianza(call)) return
        prefs().edit().putBoolean(Avisos.PREF_ACTIVO, false).apply()
        AvisosService.detener(context)
        call.resolve(estadoAvisos())
    }

    @PluginMethod
    fun avisosEstado(call: PluginCall) {
        if (!deConfianza(call)) return
        call.resolve(estadoAvisos())
    }

    private fun estadoAvisos(): JSObject {
        val p = prefs()
        return JSObject()
            .put("activo", p.getBoolean(Avisos.PREF_ACTIVO, false))
            .put("corriendo", AvisosService.corriendo)
            .put("termino", p.getBoolean(Avisos.PREF_TERMINO, true))
            .put("fallo", p.getBoolean(Avisos.PREF_FALLO, true))
            .put("aprobacion", p.getBoolean(Avisos.PREF_APROBACION, true))
    }

    private fun prefs() = context.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE)
}

/**
 * La app no trae la interfaz: carga `https://<pc>.ts.net/movil`, que sirve Lince. Fijar `server.url` hace que
 * Capacitor inyecte el puente nativo solo en ese origen.
 */
class MainActivity : BridgeActivity() {
    private var estuvoDetras = false
    private var origen: String? = null
    private val prefs by lazy { getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE) }

    override fun onCreate(savedInstanceState: Bundle?) {
        reabriendo = false
        registerPlugin(LincePlugin::class.java)
        origen = prefs.getString(ConexionActivity.URL_PC, null)?.let { Enlace.origen(it) }
        origen?.let { config = CapConfig.Builder(this).setServerUrl(it).setBackgroundColor("#0B0D0E").create() }
        super.onCreate(savedInstanceState)
        val o = origen
        if (o == null) {
            startActivity(Intent(this, ConexionActivity::class.java))
            finish()
            return
        }
        // Atrás cierra la hoja o el archivo abierto; si la página no tiene nada encima, sale como siempre.
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                bridge.webView.evaluateJavascript("window.__atras?.()") { r ->
                    if (r == "true") return@evaluateJavascript
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                    isEnabled = true
                }
            }
        })
        // El vínculo guardado en la app vuelve a ser la cookie del WebView (Android pudo limpiarla).
        Vinculo.leer(this)?.let { Vinculo.poner(o, it) }
        // Solo páginas del PC elegido; lo pendiente de cargar ("/") se sustituye por esta.
        val pedida = intent.getStringExtra(ABRIR)?.takeIf { it.startsWith("$o/movil") }
        bridge.webView.loadUrl(pedida ?: ("$o/movil" + intent.getStringExtra(ANCLA)?.let { "#$it" }.orEmpty()))
    }

    /** Tocar un aviso con Lince ya abierto: la página escucha el cambio de `#` y abre lo que anuncia. */
    override fun onNewIntent(nuevo: Intent) {
        super.onNewIntent(nuevo)
        val ancla = nuevo.getStringExtra(ANCLA) ?: return
        val o = origen ?: return
        if (Enlace.mismoOrigen(bridge.webView.url, o)) bridge.webView.evaluateJavascript("location.hash=${org.json.JSONObject.quote(ancla)}", null)
        else bridge.webView.loadUrl("$o/movil#$ancla")
    }

    override fun onResume() {
        super.onResume()
        // Si se pidió «avisar con la app cerrada», se rearma al abrir Lince: Android pudo haberlo parado.
        AvisosService.reanudar(this)
        // Al volver a primer plano sin VPN: otra vez por la pantalla de conexión (que enciende Tailscale).
        if (estuvoDetras && origen != null && Tailscale.instalado(this) && !Tailscale.hayVpn(this)) {
            startActivity(Intent(this, ConexionActivity::class.java))
        }
        estuvoDetras = false
    }

    override fun onPause() {
        CookieManager.getInstance().flush()
        super.onPause()
    }

    override fun onStop() {
        estuvoDetras = true
        CookieManager.getInstance().flush() // la cookie del emparejamiento sobrevive aunque Android mate la app
        super.onStop()
    }

    override fun onDestroy() {
        // Por defecto Tailscale queda conectado. shortcut: si Android mata la app sin avisar no llega aquí.
        if (isFinishing && !reabriendo && prefs.getBoolean(ConexionActivity.CORTAR, false)) Tailscale.pedir(this, Tailscale.DESCONECTAR)
        super.onDestroy()
    }

    companion object {
        const val ABRIR = "abrir"
        const val ANCLA = "ancla"
        @Volatile var reabriendo = false
    }
}
