//! Lo que solo sabe hacer cada sistema: abrir el explorador, tocar el portapapeles,
//! esconder los iconos del escritorio.
//!
//! **Los `return` explicitos dentro de los bloques `cfg` se quedan**, aunque clippy los vea
//! de mas. Cada funcion de aqui tiene dos cuerpos, uno por sistema, y sin el `return` el que
//! se compila funciona solo porque resulta ser el ultimo: basta con que alguien anada una
//! linea detras para que la funcion devuelva otra cosa sin que nadie lo note.
#![allow(clippy::needless_return)]

pub mod autostart;
pub mod empaquetado;
pub mod marco;
// La figura del marco y su dibujo, que no dependen del sistema. Las ventanas las ponen
// `marco` en Windows y `marco_x11` en Linux.
pub mod marco_comun;
pub mod marco_x11;
pub mod clipboard;
pub mod desktop_icons;
pub mod guardia;
pub mod ocr;
pub mod snipping;
pub mod sonido;
pub mod webview;
pub mod window_style;
// S21 (Linux): la carpeta de imagenes de XDG, xdg-open y el gestor de archivos.
pub mod xdg;
// S21 (Linux): presentarse al portal con el nombre de la app, y los atajos de Wayland.
#[cfg(target_os = "linux")]
pub mod portal;
// S44 (Linux, grabar): con que se para una grabacion, para decirlo antes de que empiece.
#[cfg(target_os = "linux")]
pub mod como_parar;
// S45 (Linux): donde el escritorio ya toca su obturador al capturar (GNOME en Wayland).
#[cfg(target_os = "linux")]
pub mod obturador_del_escritorio;
// Lo nuevo del plan de CleanShot X y Screen Studio, cada sesión debajo de su marca.
// S2 (grabación)
// S3 (fondos)
pub mod escritorio;
// S4 (capturas)
pub mod arrastrar;
// S25 (marco)
pub mod tema;
// S5 (scroll)
// S45 (Linux): leer el texto con el Tesseract del sistema. Lo usa `ocr` en Linux.
pub mod tesseract;

use std::path::Path;

/// Este hilo tiene que hacer lo suyo a su hora, este como este el procesador: se apunta en el
/// servicio de Windows que existe para eso (MMCSS, el de los programas de audio y de captura).
///
/// Para el que mira el raton y el que recibe la pantalla mientras se graba (issue #34). Con el
/// procesador ocupado (compilando, o jugando), pedir dormir 16 ms era despertar a los 60 o a
/// los 190, y en el video el puntero iba a saltos y por detras. **Subirle la prioridad no lo
/// arregla**: medido con el PC a tope, 55 miradas en 2,7 s con la normal, 57 con la mas alta y
/// 168, que son todas, asi. Solo para hilos que duermen casi todo el rato.
pub fn hilo_puntual() {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW};

        /// Se suelta al acabar el hilo y desde el mismo hilo, que es como lo pide Windows: sin
        /// soltarlo se quedaba un asa abierta por cada grabacion.
        struct Sitio(HANDLE);
        impl Drop for Sitio {
            fn drop(&mut self) {
                let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
            }
        }
        thread_local! {
            static SITIO: std::cell::RefCell<Option<Sitio>> = const { std::cell::RefCell::new(None) };
        }
        SITIO.with_borrow_mut(|sitio| {
            if sitio.is_some() {
                return;
            }
            match unsafe { AvSetMmThreadCharacteristicsW(w!("Capture"), &mut 0) } {
                Ok(asa) => *sitio = Some(Sitio(asa)),
                Err(error) => eprintln!("[winshotx] el hilo va sin hora garantizada: {error}"),
            }
        });
    }
}

/// Abre el explorador con el archivo ya seleccionado.
pub fn reveal(path: &Path) -> crate::error::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .creation_flags(0x0800_0000)
            .arg("/select,")
            .arg(path)
            .spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        xdg::ensennar(path)?;
        return Ok(());
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Err(crate::error::AppError::Unsupported)
    }
}

/// Abre la pantalla de Windows donde se desinstalan las aplicaciones.
///
/// Es hasta donde puede llegar winshotx con la Herramienta de Recortes: quitarla es cosa
/// del usuario, en su Configuracion, y se recupera desde la Store cuando quiera. Una
/// herramienta de captura no desinstala aplicaciones del sistema por su cuenta.
pub fn abrir_aplicaciones_de_windows() -> crate::error::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .creation_flags(0x0800_0000)
            .arg("ms-settings:appsfeatures")
            .spawn()?;
        return Ok(());
    }
    #[cfg(not(windows))]
    Err(crate::error::AppError::Unsupported)
}

/// Abre una carpeta en el explorador; si no existe todavia, la crea antes.
pub fn open_folder(path: &Path) -> crate::error::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .creation_flags(0x0800_0000)
            .arg(path)
            .spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        xdg::abrir(path.as_os_str())?;
        return Ok(());
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Err(crate::error::AppError::Unsupported)
}

/// Abre una direccion en el navegador que tenga puesto el usuario.
///
/// Va por `explorer` como el resto de este archivo, y no por el plugin de Tauri, para que
/// la ventana no necesite ningun permiso nuevo: quien decide que direcciones existen es
/// `crate::enlaces`, en Rust, y no la parte que se pinta.
pub fn abrir_url(url: &str) -> crate::error::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .creation_flags(0x0800_0000)
            .arg(url)
            .spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        xdg::abrir(std::ffi::OsStr::new(url))?;
        return Ok(());
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = url;
        Err(crate::error::AppError::Unsupported)
    }
}
