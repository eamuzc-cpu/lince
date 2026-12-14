package cl.lince.movil

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

/**
 * Una `AppCompatActivity` cuyo tema no desciende de `Theme.AppCompat` se cierra en `setContentView`.
 * `postSplashScreenTheme` no cuenta: solo se aplica si la Activity llama a `installSplashScreen()`.
 * Las `BridgeActivity` quedan fuera porque Capacitor llama a `setTheme` antes de `setContentView`.
 */
class ManifiestoTest {
    private fun elementos(ruta: String, etiqueta: String): List<Element> {
        val nodos = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File(ruta)).getElementsByTagName(etiqueta)
        return (0 until nodos.length).map { nodos.item(it) as Element }
    }

    @Test
    fun lasAppCompatActivityUsanTemaAppCompat() {
        val padres = elementos("src/main/res/values/styles.xml", "style").associate { it.getAttribute("name") to it.getAttribute("parent") }
        val fuentes = File("src/main/java").walk().filter { it.extension == "kt" }.joinToString("\n") { it.readText() }
        val porDefecto = elementos("src/main/AndroidManifest.xml", "application").single().getAttribute("android:theme")
        val revisadas = elementos("src/main/AndroidManifest.xml", "activity").filter {
            val clase = it.getAttribute("android:name").substringAfterLast('.')
            Regex("class $clase\\s*:\\s*AppCompatActivity\\b").containsMatchIn(fuentes)
        }
        assertTrue("no se encontró ninguna AppCompatActivity", revisadas.isNotEmpty())
        val malas = revisadas.filterNot {
            var tema = it.getAttribute("android:theme").ifEmpty { porDefecto }.removePrefix("@style/")
            while (tema in padres) tema = padres.getValue(tema).removePrefix("@style/")
            tema.startsWith("Theme.AppCompat")
        }.map { it.getAttribute("android:name") }
        assertEquals(emptyList<String>(), malas)
    }

    private val manifiesto = "src/main/AndroidManifest.xml"

    @Test
    fun elEnlaceDeEmparejamientoAbreLaApp() {
        val act = elementos(manifiesto, "activity").single { it.getAttribute("android:name") == ".EnlaceActivity" }
        assertEquals("true", act.getAttribute("android:exported"))
        val filtros = act.getElementsByTagName("intent-filter")
        val verificado = (0 until filtros.length).map { filtros.item(it) as Element }.single { it.getAttribute("android:autoVerify") == "true" }
        fun valores(e: Element, etiqueta: String) = e.getElementsByTagName(etiqueta).let { n -> (0 until n.length).map { (n.item(it) as Element).getAttribute("android:name") } }
        assertTrue(valores(verificado, "action").contains("android.intent.action.VIEW"))
        assertTrue(valores(verificado, "category").containsAll(listOf("android.intent.category.DEFAULT", "android.intent.category.BROWSABLE")))
        val datos = verificado.getElementsByTagName("data").item(0) as Element
        assertEquals("https", datos.getAttribute("android:scheme"))
        assertEquals("\${dnsPc}", datos.getAttribute("android:host"))
        assertEquals("/movil/emparejar", datos.getAttribute("android:pathPrefix"))
        assertTrue("el placeholder dnsPc tiene que estar definido en build.gradle", File("build.gradle").readText().contains("dnsPc"))
    }

    /** Solo la entrada, el enlace de emparejar y nada más puede ser llamado desde fuera. */
    @Test
    fun soloLaEntradaYElEnlaceEstanExportados() {
        val exportadas = elementos(manifiesto, "activity").filter { it.getAttribute("android:exported") == "true" }.map { it.getAttribute("android:name") }.sorted()
        assertEquals(listOf(".ArranqueActivity", ".EnlaceActivity"), exportadas)
    }

    /** El escáner de QR es el de Google (módulo de Play Services): no pide el permiso de cámara a la app. */
    @Test
    fun elEscanerNoPideCamaraPeroSiInternet() {
        val permisos = elementos(manifiesto, "uses-permission").map { it.getAttribute("android:name") }
        assertTrue(permisos.contains("android.permission.INTERNET"))
        assertTrue("la app no debe pedir CAMERA (usa el escáner de Google)", !permisos.contains("android.permission.CAMERA"))
        assertTrue(File("build.gradle").readText().contains("play-services-code-scanner"))
    }

    @Test
    fun laVersionSubio() {
        val g = File("build.gradle").readText()
        assertTrue(Regex("versionCode\\s+(\\d+)").find(g)!!.groupValues[1].toInt() >= 10)
        assertTrue(g.contains("versionName \"2.3\""))
    }

    /** Avisos con la app cerrada: sin Firebase hay un foreground service `specialUse` (Android 14+ exige tipo y permiso). */
    @Test
    fun elServicioDeAvisosEsSpecialUseYNoSeExporta() {
        val servicio = elementos(manifiesto, "service").single { it.getAttribute("android:name") == ".AvisosService" }
        assertEquals("specialUse", servicio.getAttribute("android:foregroundServiceType"))
        assertEquals("false", servicio.getAttribute("android:exported"))
        val permisos = elementos(manifiesto, "uses-permission").map { it.getAttribute("android:name") }
        assertTrue(permisos.contains("android.permission.FOREGROUND_SERVICE"))
        assertTrue(permisos.contains("android.permission.FOREGROUND_SERVICE_SPECIAL_USE"))
        assertTrue(permisos.contains("android.permission.POST_NOTIFICATIONS"))
        assertEquals("false", elementos(manifiesto, "receiver").single().getAttribute("android:exported"))
        assertTrue("el servicio tiene que estar en el código", File("src/main/java/cl/lince/movil/AvisosService.kt").exists())
    }}
