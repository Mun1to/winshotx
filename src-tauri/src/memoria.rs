//! Menos memoria en reposo (issue #27).
//!
//! Para que el atajo sea rapido, winshotx tiene hechas de antemano las paginas de la captura (una
//! por pantalla, aparcadas fuera de las pantallas) y la de Ajustes (escondida). Cada una es una
//! pagina de WebView2 viva, y con ellas el navegador, la tarjeta grafica y los demas procesos de
//! Edge: en una maquina con tres pantallas, unos 230 MB de memoria en uso cuando no se hace nada.
//!
//! WebView2 deja decirle a una pagina que esta inactiva: `MemoryUsageTargetLevel` en bajo. Edge
//! suelta cachés y devuelve a Windows lo que la pagina no esta tocando, sin parar sus scripts ni
//! cerrarla, y en reposo todo el WebView2 baja a unos 60 MB (trampa 59). Microsoft pide devolverlo
//! a normal al volver a usarla, y no lo hace solo.
//!
//! Lo que baja es la memoria que esta en uso (la columna «Memoria» del Administrador de tareas), no
//! la «confirmada»: lo que se quita pasa a la lista de espera de Windows y vuelve sin ir a disco.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::windows_mgr::{generacion_actual, OVERLAY_PREFIX};

/// Lo que se espera tras cerrar una captura antes de bajar las paginas: lo justo para que la
/// pagina acabe de soltar su lienzo (`EVENT_OVERLAY_HIDE`) y para no bajarlas si se vuelve a capturar
/// enseguida.
pub const TRAS_CERRAR: Duration = Duration::from_secs(3);

/// Lo mismo al arrancar: las paginas acaban de cargar su interfaz y de pintar su primera vez.
pub const AL_ARRANCAR: Duration = Duration::from_secs(8);

/// Si la pagina de esa ventana se puede dejar en bajo: las de la captura, que viven aparcadas, y la
/// de Ajustes mientras esta escondida. Las demas (el editor, la barra de grabar, la miniatura, el
/// menu de la bandeja) se ven cuando existen o salen a la primera pulsacion, y no se tocan.
pub(crate) fn se_baja(etiqueta: &str, visible: bool) -> bool {
    etiqueta.starts_with(OVERLAY_PREFIX) || (etiqueta == "main" && !visible)
}

/// El nivel de memoria de la pagina de esta ventana. Si WebView2 es demasiado viejo para tener el
/// ajuste (hace falta el Runtime 114), no pasa nada: la pagina se queda como estaba.
#[cfg(windows)]
pub fn nivel(window: &tauri::WebviewWindow, bajo: bool) {
    let _ = window.with_webview(move |wv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core_061::Interface;
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core) = core.cast::<ICoreWebView2_19>() else {
            return;
        };
        let _ = core.SetMemoryUsageTargetLevel(if bajo {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        });
    });
}

#[cfg(not(windows))]
pub fn nivel(_window: &tauri::WebviewWindow, _bajo: bool) {}

/// Pasado `espera` sin que haya empezado otra captura, deja en bajo las paginas escondidas.
///
/// `generacion` es la de la captura que acaba de cerrarse (o de ahora, al arrancar): si cambia, hay
/// una captura nueva en marcha y no se baja nada.
pub fn bajar_las_escondidas(app: &AppHandle, generacion: u64, espera: Duration) {
    // WebView2 es de Windows: en Linux no hay nada que bajar ni motivo para despertar un hilo.
    if !cfg!(windows) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(espera);
        if generacion_actual() != generacion {
            return;
        }
        // Las ventanas se tocan desde el hilo principal.
        let dentro = app.clone();
        let _ = app.run_on_main_thread(move || {
            if generacion_actual() != generacion {
                return;
            }
            for (etiqueta, ventana) in dentro.webview_windows() {
                if se_baja(&etiqueta, ventana.is_visible().unwrap_or(true)) {
                    nivel(&ventana, true);
                }
            }
            recoger_el_conjunto_de_trabajo();
        });
    });
}

/// Al pulsar el atajo, antes de congelar nada: las paginas de la captura vuelven a normal mientras
/// se hace la foto de las pantallas, y no cuando ya hay que pintar.
pub fn despertar(app: &AppHandle) {
    if !cfg!(windows) {
        return;
    }
    for (etiqueta, ventana) in app.webview_windows() {
        if etiqueta.starts_with(OVERLAY_PREFIX) {
            nivel(&ventana, false);
        }
    }
}

/// Al usar una pagina que estaba en bajo.
pub fn al_usar(ventana: &tauri::WebviewWindow) {
    nivel(ventana, false);
}

/// Le dice a Windows que lo que `winshotx.exe` no esta tocando puede irse a la lista de espera: se
/// queda en la memoria del sistema y vuelve sin ir a disco si se usa otra vez.
#[cfg(windows)]
fn recoger_el_conjunto_de_trabajo() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
fn recoger_el_conjunto_de_trabajo() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_ventanas_de_la_captura_se_bajan_este_donde_este() {
        assert!(se_baja("overlay-0", true));
        assert!(se_baja("overlay-2", false));
    }

    #[test]
    fn ajustes_solo_se_baja_escondida() {
        assert!(se_baja("main", false));
        assert!(!se_baja("main", true));
    }

    #[test]
    fn lo_que_se_ve_cuando_existe_no_se_toca() {
        for etiqueta in ["editor-abc", "recorder-1", "miniaturas", "tray-menu", "pin-3"] {
            assert!(!se_baja(etiqueta, false), "{etiqueta} no es de las que se bajan");
        }
    }

    #[test]
    fn tras_cerrar_se_espera_mas_que_lo_que_tarda_la_pagina_en_soltar_su_lienzo() {
        // La pagina vacia su lienzo al recibir el aviso de cerrar; bajarla antes seria bajar una
        // pagina que aun esta trabajando.
        assert!(TRAS_CERRAR >= Duration::from_secs(2));
        assert!(AL_ARRANCAR > TRAS_CERRAR);
    }
}
