use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};

use crate::capture::{Freeze, Rect};
use crate::error::Result;
use crate::record::SessionData;
use crate::settings::Settings;
use crate::windows_mgr::OverlayIntent;
use tauri_plugin_global_shortcut::Shortcut;

/// Lo que la barra de grabacion ensenna de lo que se esta grabando y no cambia mientras
/// dura: en que formato sale y si lleva sonido. Viaja dentro de cada tick para que la barra
/// no tenga que preguntar nada al abrirse.
#[derive(Debug, Clone)]
pub struct Cabecera {
    pub format: String,
    /// Si el altavoz se llego a abrir. No es lo que se pidio, es lo que hay.
    pub audio: bool,
    /// Y el microfono, idem.
    pub microphone: bool,
}

/// Todo lo que hay que compartir con el hilo de captura mientras se graba.
pub struct RecordingState {
    // S15 (agente)
    /// El id de la sesión que se está grabando: el canal de agentes lo dice en `status`.
    pub id: String,
    pub started: Instant,
    pub stop: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    pub paused_ms: Arc<AtomicU64>,
    pub pause_started: Mutex<Option<Instant>>,
    /// Lo grabado en el instante de parar, sin pausas: lo apunta `terminar` ANTES de avisar
    /// al escritor, que lo usa como duracion del video. Vale 0 mientras no se ha parado.
    pub fin_ms: Arc<AtomicU64>,
    pub frames: Arc<AtomicU64>,
    pub bytes: Arc<AtomicU64>,
    pub cabecera: Cabecera,
    /// Puesto, el escritor se ahorra las miniaturas al terminar: la carpeta se va a borrar.
    pub descartar: Arc<AtomicBool>,
    /// La etiqueta de la barra de ESTA grabacion, para cerrar esa y no la de la siguiente.
    pub barra: Option<String>,
    #[cfg(windows)]
    pub control: Option<crate::record::win::Control>,
    /// El marco que se ve alrededor de lo que se graba. Se cierra solo al soltarlo.
    #[cfg(windows)]
    pub marco: Option<crate::platform::marco::Marco>,
    /// Lo mismo en Linux, solo en X11: en Wayland el escritorio ya ensenna su aviso.
    #[cfg(target_os = "linux")]
    pub marco: Option<crate::platform::marco_x11::Marco>,
    pub writer: Option<JoinHandle<Result<SessionData>>>,
}

impl RecordingState {
    /// Lo que lleva grabado, sin contar las pausas: ni las que ya acabaron ni la que este
    /// en marcha ahora mismo.
    pub fn elapsed_ms(&self) -> u64 {
        tiempo_grabado(
            self.started.elapsed(),
            self.paused_ms.load(Ordering::Relaxed),
            self.pause_started.lock().map(|desde| desde.elapsed()),
        )
    }
}

/// El reloj de la barra: lo que ha pasado menos lo que se estuvo en pausa.
///
/// La pausa en curso se descuenta APARTE porque `paused_ms` solo se actualiza al reanudar.
/// Sin este tercer sumando, el reloj seguia corriendo mientras la grabacion estaba parada
/// y pegaba un salto hacia atras al darle a reanudar: quien miraba la barra veia un
/// cronometro que contaba lo que no se estaba grabando.
pub fn tiempo_grabado(
    desde_el_inicio: Duration,
    pausado_ms: u64,
    pausa_en_curso: Option<Duration>,
) -> u64 {
    (desde_el_inicio.as_millis() as u64)
        .saturating_sub(pausado_ms)
        .saturating_sub(pausa_en_curso.map(|p| p.as_millis() as u64).unwrap_or(0))
}

/// Las exportaciones en marcha, contadas por grabacion, para no borrarle los fotogramas a
/// una que todavia los esta leyendo.
///
/// Cerrar el editor tira la carpeta de la grabacion. Con un «Guardar» a medias, el archivo se
/// quedaba sin acabar y sin decirlo, porque la ventana que lo habria contado ya no estaba.
/// Ahora la ventana se cierra igual, la exportacion acaba por detras y la carpeta se borra
/// cuando termina la ultima que la usa.
#[derive(Default)]
pub struct Exportaciones(Mutex<HashMap<String, EnMarcha>>);

#[derive(Default)]
struct EnMarcha {
    cuantas: usize,
    /// La carpeta que hay que borrar al acabar, si alguien la tiro mientras tanto.
    tirar: Option<PathBuf>,
}

impl Exportaciones {
    /// Apunta una exportacion de `id` hasta que se suelte lo que devuelve, acabe como acabe.
    pub fn empezar(&self, id: &str) -> Exportando<'_> {
        self.0.lock().entry(id.to_string()).or_default().cuantas += 1;
        Exportando { todas: self, id: id.to_string() }
    }

    pub fn alguna(&self) -> bool {
        !self.0.lock().is_empty()
    }

    /// Borra la carpeta de `id`: ya mismo, o al acabar si se esta exportando.
    fn tirar(&self, id: &str, carpeta: PathBuf) {
        match self.0.lock().get_mut(id) {
            Some(en_marcha) => en_marcha.tirar = Some(carpeta),
            None => {
                let _ = std::fs::remove_dir_all(&carpeta);
            }
        }
    }
}

/// Una exportacion en marcha. Al soltarla, si era la ultima, se borra lo que estaba esperando.
pub struct Exportando<'a> {
    todas: &'a Exportaciones,
    id: String,
}

impl Drop for Exportando<'_> {
    fn drop(&mut self) {
        let mut todas = self.todas.0.lock();
        let Some(en_marcha) = todas.get_mut(&self.id) else {
            return;
        };
        en_marcha.cuantas -= 1;
        if en_marcha.cuantas > 0 {
            return;
        }
        if let Some(carpeta) = todas.remove(&self.id).and_then(|e| e.tirar) {
            let _ = std::fs::remove_dir_all(&carpeta);
        }
    }
}

pub struct AppState {
    pub settings: RwLock<Settings>,
    /// Pantallas congeladas de la captura en curso, una por monitor. Vacio sin ninguna
    /// abierta: se sueltan al cerrarla (`windows_mgr::close_overlays`).
    pub freezes: RwLock<Vec<Freeze>>,
    pub sessions: RwLock<HashMap<String, SessionData>>,
    pub exportaciones: Exportaciones,
    pub shortcuts: RwLock<crate::hotkeys::ShortcutStatus>,
    /// Los atajos que hemos pedido al sistema, para poder soltarlos uno a uno.
    /// Sin esta lista hay que fiarse de `unregister_all`, y no se puede: ver hotkeys.rs.
    pub registered: RwLock<Vec<Shortcut>>,
    /// Con que se ha abierto el overlay que hay en pantalla. El mismo overlay sirve
    /// para capturar y para grabar, y sin esto no podria saber si al soltar el raton
    /// toca copiar la imagen o empezar a grabar.
    pub intent: RwLock<OverlayIntent>,
    pub recording: Mutex<Option<RecordingState>>,
    /// El anillo de los ultimos segundos, si esta encendido. Va aparte de `recording`
    /// porque puede convivir con una grabacion normal: son dos capturas distintas y quien
    /// esta grabando un tutorial no tiene por que perder lo que el anillo ya tenia.
    pub replay: Mutex<Option<crate::replay::ReplayState>>,
    /// La ultima region capturada, en coordenadas del escritorio virtual. Sobrevive al
    /// cierre del overlay a proposito: repetir una captura solo sirve si se acuerda de la
    /// vez anterior, que fue otro disparo del atajo.
    pub last_region: RwLock<Option<Rect>>,
    pub temp_root: PathBuf,
    /// Si hay una captura de pantalla en curso ahora mismo (congelando o guardando).
    /// Sin este candado, pulsar el atajo dos veces seguidas muy rapido lanzaba dos
    /// `freeze_all` a la vez, y la captura de pantalla (GDI) no tolera bien que dos
    /// disparos capturen al mismo tiempo: se cruzaban entre si y todo salia mas lento.
    ///
    /// Va en un `Arc` y no suelto porque con el temporizador la captura deja de caber en
    /// una sola llamada: el candado se coge al pulsar el atajo y no se suelta hasta que
    /// terminan los tres o cinco segundos, ya en otro hilo. Prestado no podria viajar.
    capturando: Arc<AtomicBool>,
    /// Si este arranque viene de una actualizacion. Se enciende una vez en el arranque y
    /// lo apaga la interfaz al leerlo: es una noticia que se da una sola vez, no un estado.
    recien_actualizado: AtomicBool,
}

/// Se suelta el candado de `capturando` solo al destruirse, asi que un `?` que sale a
/// medio camino de `open_overlays` no lo deja puesto para siempre.
pub struct CandadoCaptura(Arc<AtomicBool>);

impl Drop for CandadoCaptura {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl AppState {
    pub fn new(settings: Settings, temp_root: PathBuf, recien_actualizado: bool) -> Self {
        Self {
            recien_actualizado: AtomicBool::new(recien_actualizado),
            settings: RwLock::new(settings),
            freezes: RwLock::new(Vec::new()),
            sessions: RwLock::new(HashMap::new()),
            exportaciones: Exportaciones::default(),
            shortcuts: RwLock::new(crate::hotkeys::ShortcutStatus::default()),
            registered: RwLock::new(Vec::new()),
            intent: RwLock::new(OverlayIntent::Capture),
            recording: Mutex::new(None),
            replay: Mutex::new(None),
            last_region: RwLock::new(None),
            temp_root,
            capturando: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn session_dir(&self, id: &str) -> PathBuf {
        self.temp_root.join("sessions").join(id)
    }

    /// Olvida una grabacion y borra su carpeta. Si se esta exportando, la carpeta espera.
    pub fn tirar_sesion(&self, id: &str) {
        let session = self.sessions.write().remove(id);
        if let Some(session) = session {
            self.exportaciones.tirar(id, session.dir);
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.lock().is_some()
    }

    /// `None` si ya habia una captura en curso: quien lo pide no debe seguir.
    pub fn intentar_capturar(&self) -> Option<CandadoCaptura> {
        self.capturando
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| CandadoCaptura(Arc::clone(&self.capturando)))
    }

    /// Cierto solo la primera vez que se pregunta, y solo si este arranque vino de una
    /// actualizacion. Se consume al leerlo para que reabrir los ajustes mas tarde no
    /// vuelva a anunciar algo que ya se conto.
    pub fn consumir_recien_actualizado(&self) -> bool {
        self.recien_actualizado.swap(false, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El reloj de la barra no puede contar el tiempo que se esta en pausa, ni siquiera el
    /// de la pausa que todavia no ha terminado. Antes contaba 10 segundos de grabacion y 5
    /// de pausa como 15, y al reanudar volvia a 10 de golpe.
    #[test]
    fn el_reloj_no_cuenta_la_pausa_que_esta_en_marcha() {
        let diez = Duration::from_secs(10);
        assert_eq!(tiempo_grabado(diez, 0, None), 10_000);
        // Dos pausas ya cerradas que sumaron tres segundos.
        assert_eq!(tiempo_grabado(diez, 3_000, None), 7_000);
        // Y una tercera que lleva dos segundos abierta: tampoco cuenta.
        assert_eq!(
            tiempo_grabado(diez, 3_000, Some(Duration::from_secs(2))),
            5_000
        );
    }

    /// Los relojes del sistema pueden ir un pelin desacompasados: la resta nunca se pasa
    /// de cero, que se veria como un numero gigante en la barra.
    #[test]
    fn el_reloj_nunca_se_pasa_por_debajo_de_cero() {
        assert_eq!(
            tiempo_grabado(Duration::from_millis(100), 150, Some(Duration::from_millis(10))),
            0
        );
    }

    fn carpeta(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winshotx-exportaciones-{nombre}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sin_exportar_nada_la_carpeta_se_borra_ya() {
        let dir = carpeta("quieta");
        Exportaciones::default().tirar("a", dir.clone());
        assert!(!dir.exists());
    }

    /// Con dos a la vez (el editor y un agente) espera a la ultima, y la de otra grabacion no
    /// la retiene.
    #[test]
    fn la_carpeta_espera_a_la_ultima_que_la_usa() {
        let dir = carpeta("dos");
        let exportaciones = Exportaciones::default();
        let primera = exportaciones.empezar("a");
        let segunda = exportaciones.empezar("a");
        let otra = exportaciones.empezar("b");
        exportaciones.tirar("a", dir.clone());
        drop(primera);
        assert!(dir.exists(), "la segunda todavia la esta leyendo");
        drop(segunda);
        assert!(!dir.exists(), "ya no la usa nadie");
        assert!(exportaciones.alguna());
        drop(otra);
        assert!(!exportaciones.alguna());
    }
}
