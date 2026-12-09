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
import android.os.PowerManager
import android.webkit.CookieManager
import com.getcapacitor.BridgeActivity
import com.getcapacitor.CapConfig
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
    /** Antes de Android 13 las notificaciones no se piden. */
    @PluginMethod
    fun permisoAvisos(call: PluginCall) {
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
        nm.notify(1, aviso) // sin permiso Android la descarta sin error
        call.resolve()
    }

    @PluginMethod
    fun ajustes(call: PluginCall) {
        activity.startActivity(Intent(activity, ConexionActivity::class.java).putExtra(ConexionActivity.AJUSTES, true))
        call.resolve()
    }

    /** La página «sin vincular» (dentro de la app) pide empezar el vínculo de nuevo: se olvida el token y se abre el escáner. */
    @PluginMethod
    fun vincular(call: PluginCall) {
        val o = context.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE).getString(ConexionActivity.URL_PC, null)
        Vinculo.borrar(context, o)
        activity.startActivity(Intent(activity, ConexionActivity::class.java).putExtra(ConexionActivity.VINCULAR, true))
        activity.finish()
        call.resolve()
    }

    /** El «ahorro de batería» de Android no se ve desde la página: de él depende la vista automática. */
    @PluginMethod
    fun energia(call: PluginCall) {
        val pm = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        call.resolve(JSObject().put("ahorro", pm.isPowerSaveMode))
    }

    /**
     * Avisos con la app cerrada: los tres interruptores viven en SharedPreferences (los lee `AvisosService`) y aquí
     * solo se enciende o se apaga el foreground service.
     */
    @PluginMethod
    fun avisosActivar(call: PluginCall) {
        prefs()
            .edit()
            .putBoolean(Avisos.PREF_ACTIVO, true)
            .putBoolean(Avisos.PREF_VENCIDO, false)
            .putBoolean(Avisos.PREF_TERMINO, call.getBoolean("termino", true) != false)
            .putBoolean(Avisos.PREF_FALLO, call.getBoolean("fallo", true) != false)
            .putBoolean(Avisos.PREF_APROBACION, call.getBoolean("aprobacion", true) != false)
            .apply()
        AvisosService.arrancar(context)
        call.resolve(estadoAvisos())
    }

    @PluginMethod
    fun avisosDesactivar(call: PluginCall) {
        prefs().edit().putBoolean(Avisos.PREF_ACTIVO, false).putBoolean(Avisos.PREF_VENCIDO, false).apply()
        AvisosService.detener(context)
        call.resolve(estadoAvisos())
    }

    @PluginMethod
    fun avisosEstado(call: PluginCall) {
        call.resolve(estadoAvisos())
    }

    private fun estadoAvisos(): JSObject {
        val p = prefs()
        return JSObject()
            .put("activo", p.getBoolean(Avisos.PREF_ACTIVO, false))
            .put("corriendo", AvisosService.corriendo)
            .put("vencido", p.getBoolean(Avisos.PREF_VENCIDO, false))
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
        // El vínculo guardado en la app vuelve a ser la cookie del WebView (Android pudo limpiarla).
        Vinculo.leer(this)?.let { Vinculo.poner(o, it) }
        // Solo páginas del PC elegido; lo pendiente de cargar ("/") se sustituye por esta.
        val pedida = intent.getStringExtra(ABRIR)?.takeIf { it.startsWith("$o/movil") }
        bridge.webView.loadUrl(pedida ?: "$o/movil")
    }

    override fun onResume() {
        super.onResume()
        // Si se pidió «avisar con la app cerrada», se rearma al abrir Lince: Android reinicia su tope de 6 h.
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
        @Volatile var reabriendo = false
    }
}
