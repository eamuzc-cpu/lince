package cl.lince.movil

/** Los equipos vinculados (PC, servidor…), cada uno con su token cifrado en la clave `token@<origen>`. Sin Android: se prueba aparte. */
object Equipos {
    const val RANURA = "token@"

    /** Orígenes válidos de las claves de preferencias, sin repetir y en orden. */
    fun de(claves: Collection<String>): List<String> =
        claves.filter { it.startsWith(RANURA) }.mapNotNull { Enlace.origen(it.removePrefix(RANURA)) }.distinct().sorted()

    /** Nombre corto para la lista: «Servidor» para el del APK, si no el primer tramo del nombre (`mi-pc`). */
    fun nombre(origen: String, servidor: String?): String =
        if (origen == servidor) "Servidor" else origen.removePrefix("https://").substringBefore('.')
}