package cl.lince.movil

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Entrada de los enlaces `https://<pc>.ts.net/movil/emparejar?c=…` (App Links, o el botón «Abrir en la app» de la página).
 * No decide nada: se lo pasa a `ConexionActivity`, que valida el enlace con `Enlace` y pide confirmar el PC.
 */
class EnlaceActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val enlace = intent?.data?.toString()
        startActivity(
            Intent(this, ConexionActivity::class.java)
                .putExtra(ConexionActivity.EMPAREJAR, enlace ?: "")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        )
        finish()
    }
}
