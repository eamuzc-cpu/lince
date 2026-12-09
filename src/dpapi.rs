//! Cifrado con Windows DPAPI: lo cifrado solo lo abre el mismo usuario de Windows en este equipo.

#[cfg(windows)]
mod win {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    };

    fn transformar(datos: &[u8], cifrar: bool) -> Option<Vec<u8>> {
        let entrada = CRYPT_INTEGER_BLOB { cbData: u32::try_from(datos.len()).ok()?, pbData: datos.as_ptr().cast_mut() };
        let mut salida = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `entrada` apunta a `datos`, vivo durante la llamada y que la API solo lee; `salida` es una estructura
        // de salida válida; los demás punteros opcionales van nulos.
        let ok = unsafe {
            if cifrar {
                CryptProtectData(&entrada, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut salida)
            } else {
                CryptUnprotectData(&entrada, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut salida)
            }
        };
        if ok == 0 || salida.pbData.is_null() {
            return None;
        }
        // SAFETY: con éxito, la API deja en `salida` un búfer de `cbData` bytes que se copia y luego se libera una vez.
        unsafe {
            let v = std::slice::from_raw_parts(salida.pbData, salida.cbData as usize).to_vec();
            LocalFree(salida.pbData.cast());
            Some(v)
        }
    }

    pub fn cifrar(datos: &[u8]) -> Option<Vec<u8>> {
        transformar(datos, true)
    }

    pub fn descifrar(datos: &[u8]) -> Option<Vec<u8>> {
        transformar(datos, false)
    }
}

#[cfg(windows)]
pub use win::{cifrar, descifrar};

// Sin DPAPI no se guarda nada: nunca se cae a texto plano.
#[cfg(not(windows))]
pub fn cifrar(_: &[u8]) -> Option<Vec<u8>> {
    None
}

#[cfg(not(windows))]
pub fn descifrar(_: &[u8]) -> Option<Vec<u8>> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta_sin_texto_en_claro() {
        let claro = b"sk-de-prueba-no-es-real";
        let cifrado = cifrar(claro).expect("DPAPI cifra");
        assert!(!cifrado.windows(claro.len()).any(|w| w == claro));
        assert_eq!(descifrar(&cifrado).as_deref(), Some(&claro[..]));
        assert_eq!(descifrar(b"basura"), None);
    }
}
