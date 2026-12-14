package cl.lince.movil

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import java.net.HttpURLConnection
import java.net.URL
import java.util.Calendar
import kotlin.concurrent.thread

/** Dibuja los avisos: canal, botones según de qué tratan, y a qué pantalla llevan al tocarlos. */
object Notas {
    const val CANAL_AVISOS = "lince_avisos"
    private const val CANAL_SILENCIO = "lince_silencio"
    const val PREFIJO = "cl.lince.movil.AVISO_"
    const val RESPUESTA = "respuesta"

    private val TITULOS = mapOf(
        "PREGUNTAR_APROBAR" to "Aprobar", "PREGUNTAR_RECHAZAR" to "Rechazar", "APROBAR" to "Sí, aprobar", "RECHAZAR" to "Sí, rechazar",
        "VOLVER" to "Cancelar", "AMPLIAR" to "Ampliar y seguir", "DETENER" to "Detener", "RESPONDER" to "Responder",
    )

    fun canales(c: Context) {
        val nm = c.getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(
            NotificationChannel(CANAL_AVISOS, "Avisos de Lince", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "Términos, fallos y aprobaciones de tus agentes."
            },
        )
        nm.createNotificationChannel(
            NotificationChannel(CANAL_SILENCIO, "Avisos en horario de silencio", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Los mismos avisos, sin sonido ni vibración."
            },
        )
    }

    /** `pregunta`: el segundo paso de aprobar o rechazar (un toque suelto en el bolsillo no decide nada). */
    fun publicar(c: Context, e: Avisos.Evento, id: Int, pregunta: String? = null) {
        val nm = c.getSystemService(NotificationManager::class.java) ?: return
        canales(c)
        val p = c.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE)
        val ahora = Calendar.getInstance().get(Calendar.HOUR_OF_DAY)
        val callado = p.getBoolean(Avisos.PREF_SILENCIO, false) && Avisos.enSilencio(ahora, p.getInt(Avisos.PREF_SILENCIO_DESDE, 22), p.getInt(Avisos.PREF_SILENCIO_HASTA, 8))
        val grupo = "lince_${e.sesion.orEmpty()}"
        val canal = if (callado) CANAL_SILENCIO else CANAL_AVISOS
        val b = Notification.Builder(c, canal)
            .setSmallIcon(R.mipmap.ic_launcher_foreground)
            .setContentTitle(if (pregunta == null) e.titulo else if (pregunta == "APROBAR") "¿Aprobar esta entrega?" else "¿Rechazar esta entrega?")
            .setAutoCancel(true)
            .setGroup(grupo)
            .setOnlyAlertOnce(true)
            .setContentIntent(abrir(c, e, id))
            .setCategory(if (e.tipo == "fallo") Notification.CATEGORY_ERROR else Notification.CATEGORY_STATUS)
        if (e.cuerpo.isNotEmpty()) b.setContentText(e.cuerpo).setStyle(Notification.BigTextStyle().bigText(e.cuerpo))
        for (a in if (pregunta == null) Avisos.botones(e) else listOf(pregunta, "VOLVER")) b.addAction(boton(c, e, id, a))
        // Android solo apila por sesión si hay un resumen del grupo.
        val resumen = Notification.Builder(c, canal).setSmallIcon(R.mipmap.ic_launcher_foreground).setContentTitle("Lince")
            .setGroup(grupo).setGroupSummary(true).setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN).setAutoCancel(true).setContentIntent(abrir(c, null, 0)).build()
        try {
            nm.notify(id, b.build())
            nm.notify(grupo, 1, resumen)
        } catch (_: SecurityException) {
            // sin POST_NOTIFICATIONS Android la descarta: el servicio sigue escuchando
        }
    }

    /** Cómo acabó lo que se pidió desde el botón. */
    fun resultado(c: Context, e: Avisos.Evento, id: Int, titulo: String, ok: Boolean) {
        val b = Notification.Builder(c, CANAL_AVISOS).setSmallIcon(R.mipmap.ic_launcher_foreground).setContentTitle(titulo).setContentText(e.cuerpo)
            .setGroup("lince_${e.sesion.orEmpty()}").setOnlyAlertOnce(true).setAutoCancel(true).setContentIntent(abrir(c, e, id))
        if (ok) b.setTimeoutAfter(8_000) // lo que salió mal se queda hasta que lo veas
        try {
            c.getSystemService(NotificationManager::class.java)?.notify(id, b.build())
        } catch (_: SecurityException) {
        }
    }

    /** Abre Lince en lo que trata el aviso; con `null`, la portada. */
    fun abrir(c: Context, e: Avisos.Evento?, id: Int): PendingIntent {
        val i = Intent(c, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK)
        e?.let { Avisos.ancla(it) }?.let { i.putExtra(MainActivity.ANCLA, it) }
        return PendingIntent.getActivity(c, id, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    private fun boton(c: Context, e: Avisos.Evento, id: Int, accion: String): Notification.Action {
        val i = Intent(c, AccionAviso::class.java).setAction(PREFIJO + accion)
            .putExtra("id", id).putExtra("tipo", e.tipo).putExtra("titulo", e.titulo).putExtra("cuerpo", e.cuerpo).putExtra("sesion", e.sesion).putExtra("sobre", e.sobre)
        // La respuesta escrita la rellena el sistema: ese PendingIntent (a un receptor propio, no exportado) tiene que ser modificable.
        val marca = if (accion == "RESPONDER" && Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else if (accion == "RESPONDER") 0 else PendingIntent.FLAG_IMMUTABLE
        val b = Notification.Action.Builder(null, TITULOS.getValue(accion), PendingIntent.getBroadcast(c, id, i, marca or PendingIntent.FLAG_UPDATE_CURRENT))
        if (accion == "RESPONDER") b.addRemoteInput(RemoteInput.Builder(RESPUESTA).setLabel("Escríbele al Director").build())
        if (Build.VERSION.SDK_INT >= 31) b.setAuthenticationRequired(true)
        return b.build()
    }
}

/** Los botones de los avisos. Usa el mismo vínculo que la app y solo las rutas que el PC abre al teléfono. */
class AccionAviso : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        // Antes de Android 12 no existe `setAuthenticationRequired`: con el teléfono bloqueado no se hace nada.
        if (c.getSystemService(KeyguardManager::class.java)?.isDeviceLocked != false) return
        val accion = i.action?.removePrefix(Notas.PREFIJO) ?: return
        val e = Avisos.Evento(
            i.getStringExtra("tipo") ?: return, i.getStringExtra("titulo").orEmpty(), i.getStringExtra("cuerpo").orEmpty(), 0,
            i.getStringExtra("sesion"), sobre = i.getStringExtra("sobre"),
        )
        val id = i.getIntExtra("id", 0)
        when (accion) {
            "PREGUNTAR_APROBAR" -> return Notas.publicar(c, e, id, "APROBAR")
            "PREGUNTAR_RECHAZAR" -> return Notas.publicar(c, e, id, "RECHAZAR")
            "VOLVER" -> return Notas.publicar(c, e, id)
        }
        val texto = RemoteInput.getResultsFromIntent(i)?.getCharSequence(Notas.RESPUESTA)?.toString().orEmpty()
        val (ruta, cuerpo) = Avisos.pedido(accion, e, texto) ?: return
        val origen = c.getSharedPreferences(ConexionActivity.PREFS, Context.MODE_PRIVATE).getString(ConexionActivity.URL_PC, null)?.let { Enlace.origen(it) }
        val token = Vinculo.leer(c)
        val app = c.applicationContext
        if (origen == null || token == null) return Notas.resultado(app, e, id, "Abre Lince: el teléfono no está vinculado", false)
        val pendiente = goAsync()
        thread(name = "lince-accion") {
            try {
                val codigo = enviar(origen, token, ruta, cuerpo)
                val hecho = when (accion) { "APROBAR" -> "Aprobado"; "RECHAZAR" -> "Rechazado"; "AMPLIAR" -> "Presupuesto ampliado"; "DETENER" -> "Detenido"; else -> "Mensaje enviado" }
                val fallo = when (codigo) { 0 -> "Sin conexión con tu PC: no se hizo nada"; 401 -> "El PC ya no reconoce este teléfono"; 409 -> "Ya no había nada que decidir"; else -> "El PC no lo aceptó ($codigo)" }
                Notas.resultado(app, e, id, if (codigo in 200..299) hecho else fallo, codigo in 200..299)
            } finally {
                pendiente.finish()
            }
        }
    }

    /** Código HTTP, o 0 si no se llegó al PC. Los plazos caben en los 10 s que Android da a un receptor. */
    private fun enviar(origen: String, token: String, ruta: String, cuerpo: String): Int {
        var c: HttpURLConnection? = null
        return try {
            c = URL(origen + ruta).openConnection() as HttpURLConnection
            c.requestMethod = "POST"
            c.connectTimeout = 4_000
            c.readTimeout = 4_000
            c.instanceFollowRedirects = false
            c.doOutput = true
            c.setRequestProperty("Cookie", "lince_disp=$token")
            c.setRequestProperty("Origin", origen)
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(cuerpo.toByteArray()) }
            c.responseCode
        } catch (_: Exception) {
            0
        } finally {
            c?.disconnect()
        }
    }
}
