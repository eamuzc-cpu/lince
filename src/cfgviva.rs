//! `lince.toml` congelado: se lee al arrancar y solo cambia en memoria cuando lo escribe Lince o el usuario pulsa
//! «Aplicar». Así un agente que edite el archivo no se da permisos en caliente.
use crate::config::Config;
use anyhow::{Context, Result};
use std::{
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
};

struct Vigente {
    cfg: Config,
    /// Texto aprobado: las ediciones de Lince parten de aquí, nunca de lo que haya en disco.
    texto: String,
    /// Último contenido del disco que el usuario ya conoce (`None`: no existía).
    visto: Option<String>,
}

pub struct ConfigViva {
    ruta: PathBuf,
    v: RwLock<Vigente>,
}

fn leer(ruta: &Path) -> Result<Vigente> {
    let texto = std::fs::read_to_string(ruta).with_context(|| format!("no se pudo leer {}", ruta.display()))?;
    let cfg = Config::desde_texto(&texto).with_context(|| format!("{} no es un lince.toml válido", ruta.display()))?;
    Ok(Vigente { cfg, visto: Some(texto.clone()), texto })
}

impl ConfigViva {
    pub fn cargar(ruta: PathBuf) -> Result<Self> {
        let v = RwLock::new(leer(&ruta)?);
        Ok(Self { ruta, v })
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    pub fn actual(&self) -> Config {
        self.v.read().unwrap_or_else(PoisonError::into_inner).cfg.clone()
    }

    pub fn texto(&self) -> String {
        self.v.read().unwrap_or_else(PoisonError::into_inner).texto.clone()
    }

    /// Se compara el contenido, no el mtime: el mtime se puede restaurar a mano.
    pub fn cambiada_fuera(&self) -> bool {
        std::fs::read_to_string(&self.ruta).ok() != self.v.read().unwrap_or_else(PoisonError::into_inner).visto
    }

    pub fn aplicar(&self) -> Result<()> {
        let nueva = leer(&self.ruta)?;
        *self.v.write().unwrap_or_else(PoisonError::into_inner) = nueva;
        Ok(())
    }

    pub fn ignorar(&self) {
        let disco = std::fs::read_to_string(&self.ruta).ok();
        self.v.write().unwrap_or_else(PoisonError::into_inner).visto = disco;
    }

    pub fn escribir(&self, nuevo: String) -> Result<()> {
        let cfg = Config::desde_texto(&nuevo)?;
        // El candado cubre la escritura: nadie ve el disco nuevo con la memoria vieja.
        let mut v = self.v.write().unwrap_or_else(PoisonError::into_inner);
        std::fs::write(&self.ruta, &nuevo).context("no se pudo escribir lince.toml")?;
        *v = Vigente { cfg, visto: Some(nuevo.clone()), texto: nuevo };
        Ok(())
    }
}

#[cfg(test)]
#[path = "cfgviva_tests.rs"]
mod tests;
