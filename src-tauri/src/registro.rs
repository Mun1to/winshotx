//! Los registros cortos de la app: un archivo por tema en su carpeta temporal.
//!
//! En una app instalada no hay consola: lo que se escribe con `eprintln!` no lo ve nadie, y lo que
//! falla solo en el equipo de quien la usa se queda en adivinar. Ninguno pasa de 32 KB: al llenarse
//! empieza de cero. Nada de lo que se apunta sale del equipo.

use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use tauri::{AppHandle, Manager};

const LLENO: u64 = 32 * 1024;

/// Lo que le pasa al foco del menu de la bandeja.
pub const BANDEJA: &str = "bandeja.log";
/// Lo que se rompe en la pantalla de captura.
pub const CAPTURA: &str = "captura.log";

/// Apunta una linea en ese registro. Si no se puede escribir no pasa nada: apuntar algo no puede
/// romper lo que se estaba haciendo.
pub fn apuntar(app: &AppHandle, archivo: &str, que: &str) {
    apuntar_en(&app.state::<crate::state::AppState>().temp_root.join(archivo), que);
}

fn apuntar_en(ruta: &Path, que: &str) {
    static ARRANQUE: OnceLock<Instant> = OnceLock::new();
    let desde = ARRANQUE.get_or_init(Instant::now).elapsed().as_secs_f64();
    let lleno = std::fs::metadata(ruta).is_ok_and(|m| m.len() > LLENO);
    let archivo = std::fs::OpenOptions::new()
        .create(true)
        .append(!lleno)
        .write(true)
        .truncate(lleno)
        .open(ruta);
    if let Ok(mut archivo) = archivo {
        let _ = writeln!(archivo, "{desde:9.3} s  {que}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_apunte_es_una_linea_y_el_archivo_no_crece_sin_fin() {
        let ruta = std::env::temp_dir().join(format!("winshotx-registro-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        apuntar_en(&ruta, "uno");
        apuntar_en(&ruta, "dos");
        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert_eq!(texto.lines().count(), 2);
        assert!(texto.lines().next().unwrap().ends_with("s  uno"));

        std::fs::write(&ruta, "x".repeat(LLENO as usize + 1)).unwrap();
        apuntar_en(&ruta, "tres");
        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert_eq!(texto.lines().count(), 1);
        assert!(texto.contains("tres"));
        let _ = std::fs::remove_file(&ruta);
    }
}
