use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::Result;

/// Que pasa justo despues de soltar el raton sobre la region elegida.
/// Son las dos formas de trabajar que pidio la gente: la que deja decidir y la que
/// no pregunta nada. Cualquier otra cosa se puede montar encima de estas dos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum CaptureFlow {
    /// Sale la barra flotante y el usuario elige: copiar, guardar, editar o grabar.
    #[default]
    Toolbar,
    /// La imagen se copia al portapapeles sola y el overlay se cierra. Cero clics.
    Instant,
}


/// En que idioma habla la aplicacion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum Language {
    /// El de Windows, si winshotx lo habla; si no, ingles. Es el de fabrica.
    #[default]
    Sistema,
    Es,
    En,
    Zh,
    Ru,
}


/// De que color se pinta la aplicacion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum Theme {
    /// El que tenga puesto Windows, y cambiando con el sin reiniciar nada. Es el de
    /// fabrica: una aplicacion que vive en la bandeja no puede ser la unica ventana
    /// blanca de un escritorio oscuro, ni al reves.
    #[default]
    Sistema,
    Claro,
    Oscuro,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub capture_shortcut: String,
    pub record_shortcut: String,
    /// La tecla que se queda con lo que ACABA de pasar. Va aparte del atajo de grabar
    /// porque hace lo contrario: aquel decide que se empieza a grabar, y este se lleva algo
    /// que ya se grabo.
    #[serde(default = "atajo_de_repeticion")]
    pub replay_shortcut: String,
    /// La tecla que captura y abre el editor de una vez, sin pasar por la barra.
    ///
    /// Va aparte del atajo de capturar porque no es lo mismo: aquel es para la captura de
    /// todos los días, que acaba en el portapapeles o en un archivo, y este es para la que
    /// hay que trabajar (señalar algo, tapar un dato, recortar). Teniendo que elegir
    /// después en la barra, la captura larga cuesta un clic más justo cuando ya sabes lo
    /// que quieres.
    #[serde(default = "atajo_de_editar")]
    pub edit_shortcut: String,
    pub save_directory: String,
    pub capture_flow: CaptureFlow,
    /// Claro, oscuro, o lo que diga Windows.
    pub theme: Theme,
    /// Espannol, ingles, o el idioma de Windows.
    pub language: Language,
    pub copy_after_capture: bool,
    pub open_editor_after_recording: bool,
    pub capture_cursor: bool,
    pub record_audio: bool,
    /// Grabar tambien la voz por el microfono. Con el del sistema puesto, van mezclados.
    #[serde(default)]
    pub record_microphone: bool,
    /// Marcar cada clic con un aro, para que una grabacion se entienda como tutorial.
    #[serde(default)]
    pub highlight_clicks: bool,
    /// Ensennar los atajos que se pulsan. Solo atajos, nunca una tecla suelta.
    #[serde(default)]
    pub highlight_keys: bool,
    pub fps: u32,
    /// Grabar siempre la pantalla en un anillo, para poder quedarse con lo ultimo que paso.
    ///
    /// Cuesta disco y maquina todo el rato, asi que viene apagado y se enciende a mano:
    /// es la unica funcion de winshotx que trabaja cuando nadie se lo ha pedido.
    #[serde(default)]
    pub replay_enabled: bool,
    /// Cuantos segundos guarda el anillo hacia atras.
    #[serde(default = "segundos_de_repeticion")]
    pub replay_seconds: u32,
    /// Que pantalla vigila, por su numero empezando en cero. `None` es la que tenga el
    /// raton al encenderlo, que es lo de fabrica: quien tiene una sola pantalla no tiene
    /// nada que elegir, y quien tiene tres suele querer la de delante.
    #[serde(default)]
    pub replay_screen: Option<u32>,
    /// A cuantos fotogramas por segundo graba el anillo. Quince es lo de fabrica y es lo
    /// que se ve bien gastando la mitad de disco; treinta y sesenta existen para quien
    /// graba algo que se mueve de verdad y tiene disco de sobra.
    #[serde(default = "fps_de_repeticion")]
    pub replay_fps: u32,
    /// A que alto se guarda lo que graba el anillo. Cero es el de la pantalla, tal cual.
    ///
    /// Bajar de 1080p a 720p deja el fotograma en menos de la mitad por cuatro milisegundos
    /// de trabajo, y para «ver que acaba de pasar» 720p se ve perfectamente. Es el ajuste
    /// que mas disco ahorra de los tres.
    #[serde(default)]
    pub replay_height: u32,
    /// Si el anillo abre el micrófono. Va aparte del de grabar (`record_microphone`) y nace
    /// apagado: el anillo corre toda la tarde, y el micro de una webcam despierta la cámara
    /// entera en cuanto alguien lo abre (la Insta360 de Munito, 7-dic-2026: con la cámara
    /// apagada en los ajustes, «grabar siempre» se la encendía).
    #[serde(default)]
    pub replay_microphone: bool,
    pub play_sound: bool,
    pub show_magnifier: bool,
    pub start_with_windows: bool,
    /// Sin icono en la bandeja (issue #35). Solo cuenta en Windows: ver `tray::se_oculta`.
    /// A los ajustes se vuelve abriendo winshotx otra vez (`arranque`), y se sale desde ellos.
    pub hide_tray_icon: bool,
    /// Segundos de espera antes de congelar la pantalla. 0 es sin espera, que es lo de
    /// siempre. Existe para poder capturar un menu abierto: pulsar el atajo lo cierra,
    /// asi que la unica forma de fotografiarlo es no capturar en ese instante.
    pub capture_delay_seconds: u32,
    /// Esconder los iconos del escritorio mientras se congela la pantalla. Se devuelven
    /// en cuanto la captura esta hecha: el overlay ya tapa el escritorio, asi que no hace
    /// falta tenerlos escondidos mas tiempo del que dura el disparo.
    pub hide_desktop_icons: bool,
    /// La tecla Impr Pant abre winshotx. Va aparte del atajo normal: se suma, no lo
    /// sustituye, asi que quien tenga el suyo puesto no lo pierde al activar esto.
    pub print_screen_capture: bool,
    /// Quedarse tambien con Win+Mayus+S. Va aparte a proposito: es la unica opcion de toda
    /// la aplicacion que le quita algo al usuario (Win+S, la busqueda), asi que no puede ir
    /// de propina con otra cosa.
    pub take_win_shift_s: bool,
    /// Falso hasta que se termina la bienvenida. Es lo que decide si al abrir la
    /// ventana se ven los cuatro pasos o directamente los ajustes.
    pub onboarded: bool,
    /// La version con la que arranco la app la ultima vez. Comparandola con la actual se
    /// sabe que se acaba de actualizar, venga de donde venga la actualizacion: desde la
    /// propia app, desde winget o reinstalando a mano. Sin esto, actualizar desde los
    /// ajustes reinicia winshotx en la bandeja y no se ve absolutamente nada.
    pub last_version: Option<String>,
    /// Lo que valia `PrintScreenKeyForSnippingEnabled` antes de que le quitaramos la
    /// tecla a la Herramienta de Recortes. Al desactivarlo se devuelve tal cual: la
    /// maquina tiene que quedarse como estaba, no como nos venga bien.
    pub snipping_key_restore: Option<u32>,
    /// Y lo que valia la lista de atajos de la tecla Windows. Misma idea: se guarda lo que
    /// hubiera para devolverlo tal cual, sin pisar las letras que apagara el usuario.
    pub disabled_hotkeys_restore: Option<String>,
    // Los ajustes nuevos del plan de CleanShot X y Screen Studio, debajo de su marca.
    // S2 (grabación)
    /// La tecla que, mientras se graba, deja una marca de zoom donde está el ratón. No se
    /// registra en Windows: se lee como los atajos de la pastilla (`record::teclas`), así
    /// que solo hace algo mientras se graba y nunca le quita la tecla a nadie.
    #[serde(default = "atajo_de_zoom")]
    pub zoom_shortcut: String,
    /// Grabar también la webcam, aparte, en la carpeta de la sesión.
    #[serde(default)]
    pub record_camera: bool,
    /// Qué cámara, por el identificador que le da Windows. `None` es la primera que haya.
    #[serde(default)]
    pub camera_device: Option<String>,
    // S3 (fondos)
    // S4 (capturas)
    /// El fondo de las capturas sueltas al copiarlas o guardarlas (E1). Apagado de serie.
    pub marco_capturas: crate::encode::marco_captura::MarcoCaptura,
    /// La miniatura que sale en la esquina después de capturar una foto (E2).
    pub miniatura: bool,
    /// Cuántos segundos se queda la miniatura antes de irse sola. Cero es hasta cerrarla.
    pub miniatura_segundos: u32,
    // S7 (cursor)
    // S8 (cámara en el Estudio)
    // S9 (presets y tapar)
    /// Los estilos guardados con nombre (D2). Solo los cambia `presets::presets_guardar`.
    pub presets: Vec<crate::presets::Preset>,
    // S10 (sonidos)
    /// La marimba al empezar a grabar (`platform::sonido::sonar_al_empezar`). Suena y acaba
    /// antes de abrir la captura de sonido, así que no queda dentro del vídeo.
    pub sonido_al_empezar: bool,
    // S40 (tamaño fijo)
    /// El tamaño de la ventana de ajustes si alguien la ha estirado a mano, en px lógicos.
    /// `None` es el de serie (`src/lib/ventanaFija.ts`). Solo lo cambia
    /// `guardar_ventana_ajustes`: la ventana manda los ajustes de cuando se abrió y no puede
    /// pisarlo con un `None` viejo.
    pub ventana_ajustes: Option<TamanoVentana>,
}

/// Lo que mide una ventana por dentro, en px lógicos (los de la escala 100 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TamanoVentana {
    pub ancho: u32,
    pub alto: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            capture_shortcut: "CmdOrCtrl+Shift+2".into(),
            record_shortcut: "CmdOrCtrl+Shift+5".into(),
            replay_shortcut: atajo_de_repeticion(),
            edit_shortcut: atajo_de_editar(),
            save_directory: default_save_dir(),
            capture_flow: CaptureFlow::Toolbar,
            theme: Theme::Sistema,
            language: Language::Sistema,
            copy_after_capture: true,
            open_editor_after_recording: true,
            capture_cursor: true,
            record_audio: false,
            record_microphone: false,
            highlight_clicks: false,
            highlight_keys: false,
            fps: 30,
            replay_enabled: false,
            replay_seconds: segundos_de_repeticion(),
            replay_screen: None,
            replay_fps: fps_de_repeticion(),
            replay_height: 0,
            replay_microphone: false,
            play_sound: false,
            show_magnifier: true,
            start_with_windows: false,
            hide_tray_icon: false,
            capture_delay_seconds: 0,
            hide_desktop_icons: false,
            print_screen_capture: false,
            take_win_shift_s: false,
            onboarded: false,
            last_version: None,
            snipping_key_restore: None,
            disabled_hotkeys_restore: None,
            // S2 (grabación)
            zoom_shortcut: atajo_de_zoom(),
            record_camera: false,
            camera_device: None,
            // S3 (fondos)
            // S4 (capturas)
            marco_capturas: Default::default(),
            // Encendida: es la pieza que lleva la captura a otra app arrastrándola, y una
            // función que hay que ir a buscar a los ajustes no la encuentra nadie.
            miniatura: true,
            miniatura_segundos: 10,
            // S7 (cursor)
            // S8 (cámara en el Estudio)
            // S9 (presets y tapar)
            presets: Vec::new(),
            // S10 (sonidos)
            // Encendido: es como se sabe, sin mirar, que ya está grabando.
            sonido_al_empezar: true,
            // S40 (tamaño fijo)
            ventana_ajustes: None,
        }
    }
}

/// Treinta segundos: es lo que dura lo que alguien quiere volver a ver. Menos no llega a
/// coger lo que acaba de pasar, porque quien lo ve tarda unos segundos en reaccionar, y
/// mucho mas es tener el disco dando vueltas para nada.
fn segundos_de_repeticion() -> u32 {
    30
}

/// Quince se ven perfectamente para entender que acaba de pasar, y son la mitad de disco y
/// la mitad de maquina que treinta. El porque, con su medicion, esta en `FPS_ANILLO`.
fn fps_de_repeticion() -> u32 {
    crate::record::buffer::FPS_ANILLO
}

/// Sigue la serie de las otras dos: capturar es la 2, grabar la 5.
fn atajo_de_repeticion() -> String {
    "CmdOrCtrl+Shift+6".into()
}

/// La captura que va al editor, al lado de la de Windows en el teclado.
///
/// `Win+Mayús+L` y no una de la serie de los números porque esta es la hermana de
/// `Win+Mayús+S`: la misma mano, una tecla al lado. `Win+L` sí la tiene cogida el sistema
/// (bloquear el equipo) y no se puede pedir, pero `Win+Mayús+L` está libre. Si en alguna
/// máquina no lo estuviera, los ajustes dejan cambiarla, y la app avisa de que no la ha
/// conseguido en vez de dejar una tecla muerta.
fn atajo_de_editar() -> String {
    "Super+Shift+KeyL".into()
}

/// La tecla de zoom al grabar (S2). `Ctrl+Mayús+9`, por tres motivos:
///
/// - es de la familia de las de winshotx (capturar es la 2, grabar la 5, repetición la 6);
/// - queda lejos de la 5 en el teclado, y fallar por una tecla al acercar no puede PARAR
///   la grabación (la 4 y la 6 están pegadas a la 5);
/// - la pulsación llega también a la aplicación que se graba, y Ctrl+Mayús+9 casi no la usa
///   nadie. No es Ctrl+Mayús+0, que Windows se guarda para cambiar el idioma del teclado,
///   ni Ctrl+Mayús+7, que en un teclado español es Ctrl+/ (comentar en los editores), ni
///   Ctrl+Mayús+Z, que es rehacer. Excel la usa para enseñar filas escondidas.
fn atajo_de_zoom() -> String {
    "CmdOrCtrl+Shift+9".into()
}

fn default_save_dir() -> String {
    dirs_pictures()
        .map(|p| p.join("winshotx").to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string())
}

fn dirs_pictures() -> Option<PathBuf> {
    // En Linux la carpeta cambia de nombre con el idioma (`~/Imágenes`) y la apunta
    // xdg-user-dirs. Sin esto se guardaba en la carpeta desde la que se arranco la app.
    #[cfg(target_os = "linux")]
    {
        crate::platform::xdg::carpeta_de_imagenes()
    }
    // En Windows basta con USERPROFILE: nada de arrastrar el crate dirs por esto.
    #[cfg(not(target_os = "linux"))]
    {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|home| home.join("Pictures"))
            .filter(|p| p.exists())
    }
}

/// El identificador de `tauri.conf.json`, que es el nombre de la carpeta de los ajustes.
#[cfg(any(windows, test))]
pub(crate) const IDENTIFICADOR: &str = "com.munir.winshotx";

/// Los ajustes leídos sin la app arrancada y sin tocar el archivo, o None si no hay o no se
/// entienden. Es para `winshotx.exe --restore-windows-keys`, que corre desde el desinstalador
/// sin `AppHandle`; la app los lee con `load`.
pub(crate) fn leer_sin_la_app() -> Option<Settings> {
    let raw = std::fs::read_to_string(ruta_sin_la_app()?).ok()?;
    serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()
}

/// La misma que `config_path`: Tauri la saca de `dirs::config_dir()` más el identificador, y
/// en Windows eso es la carpeta conocida `RoamingAppData` del usuario.
#[cfg(windows)]
fn ruta_sin_la_app() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    let carpeta = unsafe {
        let ruta = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None).ok()?;
        let texto = ruta.to_string();
        CoTaskMemFree(Some(ruta.0 as *const _));
        texto.ok()?
    };
    Some(PathBuf::from(carpeta).join(IDENTIFICADOR).join("settings.json"))
}

#[cfg(not(windows))]
fn ruta_sin_la_app() -> Option<PathBuf> {
    None
}

fn config_path(app: &AppHandle) -> Result<PathBuf> {
    let dir = app.path().app_config_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    let Ok(path) = config_path(app) else {
        return Settings::default();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Settings::default();
    };
    // El Bloc de notas y PowerShell guardan UTF-8 con marca de orden de bytes, y con esos
    // tres bytes delante serde no lee ni la primera llave. Sin quitarlos, editar el archivo
    // a mano borra la configuracion entera sin decir nada.
    let raw = raw.trim_start_matches('\u{feff}');

    let Ok(mut settings) = serde_json::from_str::<Settings>(raw) else {
        // Se aparta antes de que la app lo pise con los valores por defecto: unos ajustes
        // que no se entienden se pueden arreglar a mano, pero no si ya no estan.
        let _ = std::fs::rename(&path, path.with_extension("json.roto"));
        return Settings::default();
    };

    // Quien ya tenia winshotx configurado no esta estrenandolo. Si el archivo viene de
    // una version anterior a la bienvenida no trae la clave, y sin esto le saldrian los
    // cuatro pasos a todo el mundo al actualizar.
    let decidido = serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|valor| valor.get("onboarded").cloned())
        .is_some();
    if !decidido {
        settings.onboarded = true;
    }
    settings
}

/// Si este arranque viene de una actualizacion, mirando lo que quedo guardado la ultima
/// vez. `onboarded` separa actualizar de estrenar: en una instalacion nueva no hay
/// version anterior con la que comparar y la ventana ya se abre sola con la bienvenida.
///
/// Que `guardada` sea `None` cuenta como actualizacion: significa que los ajustes vienen
/// de una version que todavia no apuntaba esto, o sea que se ha actualizado desde ella.
pub fn viene_de_actualizar(guardada: Option<&str>, actual: &str, onboarded: bool) -> bool {
    onboarded && guardada != Some(actual)
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    let path = config_path(app)?;
    std::fs::write(path, serde_json::to_string_pretty(settings)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `leer_sin_la_app` tiene que dar con el mismo archivo que la app: si el identificador de
    /// `tauri.conf.json` cambia y esto no, el desinstalador no encuentra los ajustes y deja las
    /// teclas de Windows sin devolver.
    #[test]
    fn los_ajustes_sin_la_app_estan_donde_los_deja_tauri() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("leer tauri.conf.json");
        assert_eq!(conf["identifier"].as_str(), Some(IDENTIFICADOR));
        #[cfg(windows)]
        {
            let appdata = std::env::var_os("APPDATA").expect("APPDATA");
            assert_eq!(
                ruta_sin_la_app().expect("la ruta"),
                PathBuf::from(appdata).join(IDENTIFICADOR).join("settings.json")
            );
        }
    }

    /// S40: quien viene de la 0.5.0 no trae tamaño guardado y abre al de serie; y el que se
    /// guarda va y vuelve tal cual, con el nombre que lee el frontend.
    #[test]
    fn el_tamanno_de_la_ventana_de_ajustes_se_lee_y_se_guarda() {
        let viejos: Settings =
            serde_json::from_value(serde_json::json!({ "captureShortcut": "Alt+KeyX" })).unwrap();
        assert_eq!(viejos.ventana_ajustes, None);

        let mut settings = Settings::default();
        settings.ventana_ajustes = Some(TamanoVentana { ancho: 1000, alto: 760 });
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["ventanaAjustes"], serde_json::json!({ "ancho": 1000, "alto": 760 }));
        let vuelta: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(vuelta.ventana_ajustes, Some(TamanoVentana { ancho: 1000, alto: 760 }));
    }

    /// Quien actualice desde una version sin la tecla del editor tiene que encontrarsela
    /// puesta, no vacia: un atajo en blanco no se registra y la funcion no existiria.
    #[test]
    fn unos_ajustes_de_antes_de_la_tecla_del_editor_la_traen_de_fabrica() {
        let viejos = serde_json::json!({
            "captureShortcut": "Alt+KeyX",
            "recordShortcut": "Alt+KeyV"
        });
        let settings: Settings = serde_json::from_value(viejos).expect("leer los ajustes");
        assert_eq!(settings.edit_shortcut, "Super+Shift+KeyL");
        assert_eq!(settings.capture_shortcut, "Alt+KeyX", "y sin pisar lo que habia");
    }

    /// Un `settings.json` escrito por una version anterior no trae las claves nuevas. Sin
    /// el `default` del contenedor, serde falla ahi y `load` aparta el archivo entero y
    /// devuelve los valores de fabrica: quien actualice pierde sus atajos sin enterarse.
    #[test]
    fn unos_ajustes_de_antes_del_temporizador_se_leen_enteros() {
        let viejo = r#"{
            "captureShortcut": "Alt+KeyX",
            "saveDirectory": "D:\\capturas",
            "showMagnifier": false
        }"#;
        let settings: Settings = serde_json::from_str(viejo).expect("no se ha podido leer");

        assert_eq!(settings.capture_shortcut, "Alt+KeyX");
        assert_eq!(settings.save_directory, "D:\\capturas");
        assert!(!settings.show_magnifier);
        assert_eq!(settings.capture_delay_seconds, 0, "el temporizador nace apagado");
        assert!(!settings.hide_desktop_icons, "los iconos no se tocan sin pedirlo");
    }

    /// Issue #35: el icono de la bandeja es la puerta que todos conocen. Quien actualice no lo
    /// puede perder sin haberlo pedido, y a quien lo pida se le tiene que recordar.
    #[test]
    fn el_icono_de_la_bandeja_solo_se_oculta_si_se_pide() {
        let viejos: Settings =
            serde_json::from_str(r#"{"captureShortcut":"Alt+KeyX"}"#).expect("leer los ajustes");
        assert!(!viejos.hide_tray_icon);
        let pedido: Settings = serde_json::from_str(r#"{"hideTrayIcon":true}"#).expect("leer los ajustes");
        assert!(pedido.hide_tray_icon);
        let guardado = serde_json::to_string(&pedido).expect("guardar los ajustes");
        assert!(guardado.contains(r#""hideTrayIcon":true"#), "con el nombre que lee el frontend");
    }

    /// Quien actualice desde una version sin la grabacion de S2 se encuentra la tecla de
    /// zoom puesta y la camara apagada, sin perder lo suyo.
    #[test]
    fn unos_ajustes_de_antes_de_la_tecla_de_zoom_la_traen_de_fabrica() {
        let viejos = serde_json::json!({ "recordShortcut": "Alt+KeyV" });
        let settings: Settings = serde_json::from_value(viejos).expect("leer los ajustes");
        assert_eq!(settings.zoom_shortcut, "CmdOrCtrl+Shift+9");
        assert!(!settings.record_camera, "la cámara nace apagada");
        assert!(!settings.replay_microphone, "el anillo no abre el micro sin pedírselo");
        assert_eq!(settings.camera_device, None);
        assert_eq!(settings.record_shortcut, "Alt+KeyV");
        assert!(
            crate::record::teclas::TeclaZoom::de_atajo(&settings.zoom_shortcut).is_some(),
            "la de fábrica se tiene que entender"
        );
    }

    // S10 (sonidos)
    /// Quien actualice desde la 0.4.0 se encuentra la marimba de empezar encendida, y quien
    /// la apague la sigue teniendo apagada.
    #[test]
    fn el_sonido_al_empezar_nace_encendido_y_se_recuerda_apagado() {
        let viejos = serde_json::json!({ "recordShortcut": "Alt+KeyV" });
        let settings: Settings = serde_json::from_value(viejos).expect("leer los ajustes");
        assert!(settings.sonido_al_empezar);
        let apagado = serde_json::json!({ "sonidoAlEmpezar": false });
        let settings: Settings = serde_json::from_value(apagado).expect("leer los ajustes");
        assert!(!settings.sonido_al_empezar);
    }

    /// Las tres opciones que ofrece la interfaz tienen que caber en el tipo del campo.
    /// Es un `u32`: un valor negativo o con decimales no llegaria nunca hasta aqui.
    #[test]
    fn las_esperas_que_ofrece_la_interfaz_se_guardan_y_se_releen() {
        for segundos in [0u32, 3, 5] {
            let settings = Settings {
                capture_delay_seconds: segundos,
                ..Settings::default()
            };
            let json = serde_json::to_string(&settings).expect("no se ha podido escribir");
            let vuelta: Settings = serde_json::from_str(&json).expect("no se ha podido leer");
            assert_eq!(vuelta.capture_delay_seconds, segundos);
        }
    }

    /// Los cuatro casos de abrir los ajustes solos al arrancar. El que de verdad importa
    /// es el tercero: unos ajustes guardados por una version que no apuntaba `lastVersion`
    /// tienen que contar como actualizacion, porque si no, la primera vez que alguien
    /// actualiza a una version con esto dentro no se le abre nada y parece que no funciona.
    #[test]
    fn solo_se_abre_sola_cuando_de_verdad_se_ha_actualizado() {
        assert!(
            !viene_de_actualizar(Some("0.1.12"), "0.1.12", true),
            "la misma version de siempre no es ninguna novedad"
        );
        assert!(
            viene_de_actualizar(Some("0.1.11"), "0.1.12", true),
            "cambiar de version es lo que hay que anunciar"
        );
        assert!(
            viene_de_actualizar(None, "0.1.12", true),
            "sin version guardada, los ajustes vienen de una version anterior a esto"
        );
        assert!(
            !viene_de_actualizar(None, "0.1.12", false),
            "recien instalada ya se abre la bienvenida: no hay nada que actualizar"
        );
    }
}
