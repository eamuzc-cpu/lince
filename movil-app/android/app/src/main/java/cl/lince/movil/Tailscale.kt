package cl.lince.movil

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.Log

/** Lo poco que se le puede pedir a la app de Tailscale desde otra app. */
object Tailscale {
    private const val PAQUETE = "com.tailscale.ipn"
    const val CONECTAR = "com.tailscale.ipn.CONNECT_VPN"
    const val DESCONECTAR = "com.tailscale.ipn.DISCONNECT_VPN"

    fun instalado(c: Context): Boolean = try {
        c.packageManager.getPackageInfo(PAQUETE, 0)
        true
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

    /** ¿Hay alguna VPN activa? (Android no dice cuál: el ping al PC decide si sirve.) */
    fun hayVpn(c: Context): Boolean {
        val cm = c.getSystemService(ConnectivityManager::class.java) ?: return false
        @Suppress("DEPRECATION")
        return cm.allNetworks.any { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
    }

    /** La Activity es la vía preferida (despierta la app detenida); si no se puede, el broadcast. */
    fun pedir(c: Context, accion: String) {
        if (accion == CONECTAR) {
            try {
                c.startActivity(Intent(accion).setClassName(PAQUETE, "$PAQUETE.AutomationActivity").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                return
            } catch (e: Exception) {
                Log.w("Lince", "sin AutomationActivity, uso el broadcast", e)
            }
        }
        c.sendBroadcast(Intent(accion).setClassName(PAQUETE, "$PAQUETE.IPNReceiver"))
    }
}
