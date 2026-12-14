package cl.lince.movil

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.webkit.CookieManager
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/**
 * Vigila `GET /api/eventos` con la cookie del teléfono y avisa de cada `aviso_movil` aunque la app esté cerrada.
 * Sin Firebase ni terceros: un solo GET SSE dentro de un foreground service `specialUse`: `dataSync` se corta a las 6 h en
 * Android 15+. Google Play revisa ese tipo; este APK se instala directamente.
 */
class AvisosService : Service() {
    @Volatile private var detenido = false
    @Volatile private var actual: HttpURLConnection? = null
    private var hilo: Thread? = null
    private val ids = AtomicInteger((System.currentTimeMillis() / 1000 % 9000).toInt()) // tras un reinicio no pisa los avisos que siguen a la vista

    private val prefs by lazy { getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE) }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == DETENER) {
            prefs.edit().putBoolean(Avisos.PREF_ACTIVO, false).apply()
            parar()
            return START_NOT_STICKY
        }
        fijo() // el sistema exige el aviso permanente tras `startForegroundService`; es el mismo y no parpadea (setOnlyAlertOnce)
        if (hilo?.isAlive == true) return START_NOT_STICKY
        // El vínculo es la cookie HttpOnly del WebView; si Android la limpió, el token cifrado de la app.
        val origen = prefs.getString(ConexionActivity.URL_PC, null)
        val token = origen?.let { Avisos.tokenDeCookie(CookieManager.getInstance().getCookie(it)) ?: Vinculo.leer(this) }
        if (origen == null || token == null) {
            parar() // sin vínculo no hay nada que vigilar (`arrancar` ya no llega aquí sin dirección del PC)
            return START_NOT_STICKY
        }
        detenido = false
        corriendo = true
        vigilar(origen, token)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        detenido = true
        corriendo = false
        actual?.disconnect()
        super.onDestroy()
    }

    // ---------- red ----------

    private fun vigilar(origen: String, token: String) {
        hilo = thread(name = "lince-avisos", isDaemon = true) {
            var espera = ESPERA_MIN
            // Lo visto se guarda: al reconectar el PC reenvía lo que cayó mientras no había conexión (por número, no por reloj).
            val memoria = Avisos.Memoria(Avisos.Cursor.leer(prefs.getString(Avisos.PREF_CURSOR, null)))
            while (!detenido) {
                val desde = System.currentTimeMillis()
                val r = conectar(origen, token, memoria)
                if (detenido) return@thread
                if (r == REVOCADO) {
                    revocado()
                    return@thread
                }
                // Solo se baja la espera si la conexión duró: un servidor que cierra al instante no la reinicia.
                if (r == CONECTADO && System.currentTimeMillis() - desde > 30_000) espera = ESPERA_MIN
                try {
                    Thread.sleep(espera)
                } catch (_: InterruptedException) {
                    return@thread
                }
                espera = (espera * 2).coerceAtMost(ESPERA_MAX)
            }
        }
    }

    private fun conectar(origen: String, token: String, memoria: Avisos.Memoria): Int {
        var c: HttpURLConnection? = null
        return try {
            val desde = memoria.cursor?.let { "?aviso_desde=$it" }.orEmpty()
            c = URL("$origen/api/eventos$desde").openConnection() as HttpURLConnection
            c.requestMethod = "GET"
            c.connectTimeout = 10_000
            c.readTimeout = 90_000 // el servidor manda un comentario de KeepAlive cada 15 s
            c.instanceFollowRedirects = false
            c.setRequestProperty("Cookie", "lince_disp=$token")
            c.setRequestProperty("Accept", "text/event-stream")
            c.setRequestProperty("Cache-Control", "no-cache")
            actual = c
            when (Avisos.clasificar(c.responseCode)) {
                Avisos.Respuesta.REVOCADO -> return REVOCADO // 401: el PC no reconoce este teléfono (o el token caducó)
                Avisos.Respuesta.REINTENTAR -> return FALLO  // 403/503 (acceso apagado en el PC), red caída…: se reintenta con espera
                Avisos.Respuesta.ABIERTO -> {}
            }
            c.inputStream.bufferedReader(Charsets.UTF_8).use { lector ->
                val troceador = Avisos.Troceador()
                var linea = lector.readLine() ?: return FALLO
                while (!detenido) {
                    troceador.linea(linea)?.let { atender(it, memoria) }
                    linea = lector.readLine() ?: break
                }
            }
            CONECTADO
        } catch (_: Exception) {
            FALLO
        } finally {
            actual = null
            c?.disconnect()
        }
    }

    private fun atender(cuerpo: String, memoria: Avisos.Memoria) {
        val e = Avisos.leer(cuerpo) ?: return
        val nuevo = memoria.nuevo(e)
        memoria.cursor?.let { prefs.edit().putString(Avisos.PREF_CURSOR, it.toString()).apply() }
        if (nuevo && Avisos.debeAvisar(e, interruptores())) Notas.publicar(this, e, 1000 + ids.getAndIncrement() % 9000)
    }

    private fun interruptores() = Avisos.Interruptores(
        termino = prefs.getBoolean(Avisos.PREF_TERMINO, true),
        fallo = prefs.getBoolean(Avisos.PREF_FALLO, true),
        aprobacion = prefs.getBoolean(Avisos.PREF_APROBACION, true),
        presupuesto = prefs.getBoolean(Avisos.PREF_PRESUPUESTO, true),
    )

    // ---------- notificaciones ----------

    private fun canales() {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(
            NotificationChannel(CANAL_VIGIA, "Lince vigilando", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Aviso permanente mientras Lince escucha a tu PC."
                setShowBadge(false)
            },
        )
    }

    /** El aviso permanente y discreto, con «Detener» para apagarlo sin abrir la app. */
    private fun fijo() {
        canales()
        val detener = PendingIntent.getService(
            this, 1, Intent(this, AvisosService::class.java).setAction(DETENER),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = Notification.Builder(this, CANAL_VIGIA)
            .setSmallIcon(R.mipmap.ic_launcher_foreground)
            .setContentTitle("Lince: vigilando tus agentes")
            .setContentText("Los avisos llegan aunque cierres la app.")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(Notas.abrir(this, null, 0))
            .addAction(R.mipmap.ic_launcher_foreground, "Detener", detener)
            .build()
        if (Build.VERSION.SDK_INT >= 34) startForeground(FIJO, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE) else startForeground(FIJO, n)
    }

    // ---------- parar ----------

    private fun revocado() {
        // El PC ya no reconoce este teléfono: dejar el interruptor apagado y no insistir.
        prefs.edit().putBoolean(Avisos.PREF_ACTIVO, false).apply()
        parar()
    }

    private fun parar() {
        detenido = true
        actual?.disconnect()
        hilo?.interrupt()
        hilo = null
        corriendo = false
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    companion object {
        private const val CANAL_VIGIA = "lince_vigia"
        private const val FIJO = 100
        private const val DETENER = "cl.lince.movil.DETENER_AVISOS"
        private const val ESPERA_MIN = 2_000L
        private const val ESPERA_MAX = 60_000L
        private const val CONECTADO = 0
        private const val FALLO = 1
        private const val REVOCADO = 2

        @Volatile var corriendo = false
        @Volatile private var ultimoArranque = 0L

        private fun prefsDe(c: Context) = c.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE)

        /** Pide el servicio (el arranque en primer plano hay que hacerlo desde la app visible: plugin o Activity). Solo con vínculo. */
        fun arrancar(c: Context) {
            if (prefsDe(c).getString(ConexionActivity.URL_PC, null) == null) return
            // Varios `onResume` seguidos no rearman el servicio ni repiten su aviso permanente.
            val ahora = System.currentTimeMillis()
            if (ahora - ultimoArranque < 3_000) return
            ultimoArranque = ahora
            try {
                c.startForegroundService(Intent(c, AvisosService::class.java))
            } catch (_: Exception) {
                // Android puede negarlo desde el fondo; se reintenta al volver a abrir la app.
            }
        }

        /** Al volver Lince a primer plano: si quedó pedido, se rearma. */
        fun reanudar(c: Context) {
            if (corriendo) return
            if (!prefsDe(c).getBoolean(Avisos.PREF_ACTIVO, false)) return
            arrancar(c)
        }

        fun detener(c: Context) {
            c.stopService(Intent(c, AvisosService::class.java))
        }
    }
}
