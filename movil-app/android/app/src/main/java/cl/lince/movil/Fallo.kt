package cl.lince.movil

import android.app.Activity
import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File

/** Si la app se cae, guarda el stack trace para mostrarlo al siguiente arranque (sin adb ni logcat). */
class LinceApp : Application() {
    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        val anterior = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { hilo, e ->
            try {
                val version = base.packageManager.getPackageInfo(base.packageName, 0).versionName
                val informe = "Lince $version · Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) · " +
                    "${Build.MANUFACTURER} ${Build.MODEL}\nhilo: ${hilo.name}\n\n${e.stackTraceToString()}"
                // El informe se comparte a mano: nunca debe llevar el código de emparejamiento.
                File(base.filesDir, FALLO).writeText(informe.replace(Regex("c=[0-9a-f]{16,64}"), "c=***").take(50_000))
            } catch (_: Throwable) {
            }
            anterior?.uncaughtException(hilo, e)
        }
    }

    companion object {
        const val FALLO = "fallo.txt"
    }
}

/**
 * Entrada de la app. Solo vistas y tema del sistema (sin AppCompat ni Capacitor): tiene que abrir aunque lo demás
 * esté roto.
 */
class ArranqueActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val archivo = File(filesDir, LinceApp.FALLO)
        if (!archivo.exists()) return seguir()
        val informe = archivo.readText()
        val caja = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            fitsSystemWindows = true
        }
        fun texto(t: String) = TextView(this).apply {
            text = t
            setPadding(32, 24, 32, 24)
        }
        fun boton(t: String, alPulsar: () -> Unit) = caja.addView(Button(this).apply {
            text = t
            isAllCaps = false
            setOnClickListener { alPulsar() }
        })
        caja.addView(texto("Lince se cerró por un error. Cópialo o compártelo para poder arreglarlo.").apply { textSize = 18f })
        boton("Copiar") {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Error de Lince", informe))
            Toast.makeText(this, "Copiado", Toast.LENGTH_SHORT).show()
        }
        boton("Compartir") {
            val enviar = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, informe)
            startActivity(Intent.createChooser(enviar, "Enviar el error"))
        }
        boton("Continuar") {
            archivo.delete()
            seguir()
        }
        caja.addView(ScrollView(this).apply { addView(texto(informe).apply { setTextIsSelectable(true) }) })
        setContentView(caja)
    }

    private fun seguir() {
        startActivity(Intent(this, ConexionActivity::class.java).putExtra(ConexionActivity.ATAJO, intent.getStringExtra(ConexionActivity.ATAJO)))
        finish()
    }
}
