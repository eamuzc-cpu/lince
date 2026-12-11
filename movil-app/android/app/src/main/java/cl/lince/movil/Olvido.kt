package cl.lince.movil

/**
 * Lo que «Desvincular» borra de las preferencias de la app: el token cifrado, la dirección del PC, el cursor de avisos y la marca
 * de «avisos vencidos». Está aparte para probarlo sin Android (`OlvidoTest`): si alguien agrega otro dato del vínculo, debe sumarlo aquí.
 */
object Olvido {
    val CLAVES = listOf(Vinculo.CLAVE, ConexionActivity.URL_PC, Avisos.PREF_CURSOR, Avisos.PREF_VENCIDO)
}
