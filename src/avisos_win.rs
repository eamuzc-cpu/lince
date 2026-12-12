//! Aviso nativo de Windows (toast) sin dependencias: PowerShell con las clases WinRT de notificaciones.
//! shortcut: se muestra con la identidad de PowerShell (Lince no tiene AUMID registrado) y el clic no abre Lince; para
//! eso haría falta registrar un AUMID con acceso directo en el menú Inicio.

/// Texto seguro dentro de XML y de una cadena de PowerShell entre comillas simples.
pub fn escapar(t: &str) -> String {
    t.chars()
        .take(200)
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&apos;".into(),
            c if c.is_control() => " ".into(),
            c => c.to_string(),
        })
        .collect()
}

pub fn toast(titulo: &str, texto: &str) {
    #[cfg(all(windows, not(test)))]
    {
        use std::os::windows::process::CommandExt;
        let xml = format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>", escapar(titulo), escapar(texto));
        let guion = format!(
            "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]>$null;\
             [Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]>$null;\
             $x=New-Object Windows.Data.Xml.Dom.XmlDocument;$x.LoadXml('{xml}');\
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}}\\WindowsPowerShell\\v1.0\\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($x))"
        );
        const SIN_VENTANA: u32 = 0x0800_0000;
        if let Err(e) = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &guion]).creation_flags(SIN_VENTANA).spawn() {
            crate::registro(&format!("no se pudo mostrar el aviso de Windows: {e}"));
        }
    }
    #[cfg(any(not(windows), test))]
    let _ = (titulo, texto);
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapar_no_deja_salir_del_xml_ni_de_la_cadena() {
        let t = super::escapar("a'b<c>&\"d\n");
        assert!(!t.contains('\'') && !t.contains('<') && !t.contains('\n'));
        assert_eq!(t, "a&apos;b&lt;c&gt;&amp;&quot;d ");
    }
}
