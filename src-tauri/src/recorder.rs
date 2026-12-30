#[cfg(windows)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbaImage;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::capture::Rect;
use crate::error::{AppError, Result};
use crate::record::{self, FrameCache, SessionData};
#[cfg(windows)]
use crate::state::Cabecera;
use crate::state::{AppState, RecordingState};
use crate::windows_mgr;

pub const EVENT_TICK: &str = "winshotx://recording-tick";
pub const EVENT_SESSION_READY: &str = "winshotx://session-ready";
/// Las miniaturas de la tira ya estan en disco: el editor vuelve a pedir los fotogramas.
pub const EVENT_SESSION_THUMBS: &str = "winshotx://session-thumbs";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordOptions {
    pub format: String,
    pub fps: u32,
    /// Lo que suena por los altavoces.
    pub audio: bool,
    /// Y la voz de quien graba. Con los dos, cada uno va a su pista (`record::pistas`).
    #[serde(default)]
    pub microphone: bool,
    /// Marcar cada clic con un aro, para que se vea donde se esta pulsando.
    #[serde(default)]
    pub highlight_clicks: bool,
    /// Ensennar los atajos que se pulsan, en una pastilla abajo. Solo atajos: una tecla
    /// suelta no sale nunca, para que una contrasenna escrita no acabe dentro del video.
    #[serde(default)]
    pub highlight_keys: bool,
    /// La ventana que se graba, si se graba UNA ventana y no un trozo de pantalla.
    ///
    /// Con esto puesto se le pide a Windows esa ventana en concreto, asi que lo que pase
    /// por delante no sale en el video. Sin esto, se graba la region de la pantalla, que
    /// es lo de siempre y lo que vale para grabar varias cosas a la vez.
    #[serde(default)]
    #[cfg_attr(not(windows), allow(dead_code))]
    pub window: Option<isize>,
    // S15 (agente)
    /// La webcam de ESTA grabación. `None` es lo de los ajustes (`record_camera`), que es lo
    /// que manda siempre el overlay; lo pone el canal de agentes cuando se lo piden.
    #[serde(default)]
    pub camara: Option<bool>,
    /// La marimba de empezar. `None` es lo de los ajustes. Un agente la manda apagada salvo
    /// que se la pidan: no hace sonar nada en el PC de nadie sin que se lo digan.
    #[serde(default)]
    pub marimba: Option<bool>,
}

/// Lo que la barra ensenna, cinco veces por segundo.
///
/// Lleva tambien lo que no cambia (formato, sonido) para que la barra no tenga que pedir
/// nada al abrirse: el primer tick ya lo trae todo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingTick {
    pub elapsed_ms: u64,
    pub frames: u64,
    pub bytes: u64,
    pub paused: bool,
    /// Ya se ha pulsado parar y se estan haciendo las miniaturas: la barra ensenna
    /// «Guardando…» y apaga los botones. Es el ultimo tick que llega.
    pub saving: bool,
    /// «video» o «gif».
    pub format: String,
    /// Si el sonido del sistema esta entrando de verdad.
    pub audio: bool,
    /// Y el microfono.
    pub microphone: bool,
    /// Cuanto mas se puede grabar, si queda poco disco (`record::disco`).
    pub disco_queda_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub region: Rect,
    pub fps: u32,
    pub frame_count: u32,
    pub duration_ms: u64,
    pub has_audio: bool,
    /// Si se pulso algo durante la grabacion. Sin clics no hay nada a lo que acercarse, y
    /// ofrecer el zoom en el editor seria ofrecer un interruptor que no hace nada.
    pub has_clicks: bool,
    /// Si el cursor de Windows quedo dentro de los fotogramas.
    pub cursor_baked: bool,
    pub format: String,
    pub mp4_path: Option<String>,
    /// S11 (pistas): la ruta del WAV con el sonido del PC, si la grabacion lo trae aparte.
    /// Con esto el editor ensenna su mando y lo pone a sonar en la vista previa.
    pub sonido_pc: Option<String>,
    /// Y la del microfono.
    pub microfono: Option<String>,
    /// Lo más alto que sonó cada pista, de 0 (nada) a 1 (el tope). El editor avisa con esto
    /// de una pista muda o casi muda. Sin dato (sesiones de antes), `None` y no avisa.
    pub pico_pc: Option<f32>,
    pub pico_microfono: Option<f32>,
    /// Cuántos decibelios se subió el sonido del PC al grabar porque llegó casi mudo
    /// (`pistas::nivelar_si_casi_muda`), para que el editor lo diga. Sin subir, `None`.
    pub subida_pc: Option<f32>,
    /// La vista previa se intento escribir y no salio (`replay::previa_fallida`): el editor
    /// deja de esperarla aunque se haya perdido el aviso.
    pub previa_fallida: bool,
    /// La paro la app porque el disco se llenaba: el editor lo dice al abrirla.
    pub parada_por_disco: bool,
}

/// Las grabaciones que no paro quien grababa, sino la app, porque faltaba disco. Solo dura lo
/// que la app abierta: es para contarlo al abrir el editor, no un dato de la grabacion.
static PARADAS_POR_DISCO: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(Vec::new());

fn parada_por_disco(id: &str) -> bool {
    PARADAS_POR_DISCO.lock().iter().any(|p| p == id)
}

impl From<&SessionData> for SessionInfo {
    fn from(data: &SessionData) -> Self {
        let (sonido_pc, microfono) = record::pistas::rutas(data);
        // Solo de las pistas que existen: un pico sin su archivo no avisaría de nada útil.
        let nivel = |ruta: &Option<String>, pico: Option<u16>| {
            ruta.as_ref().and(pico).map(|p| (f32::from(p) / f32::from(i16::MAX)).min(1.0))
        };
        let pistas = data.pistas.clone().unwrap_or_default();
        let pico_pc = nivel(&sonido_pc, pistas.pico_sistema);
        let pico_microfono = nivel(&microfono, pistas.pico_microfono);
        let subida_pc = sonido_pc.as_ref().and(pistas.subida_sistema);
        Self {
            id: data.id.clone(),
            region: data.region,
            fps: data.fps,
            frame_count: data.frames.len() as u32,
            duration_ms: data.duration_ms(),
            has_audio: data.has_audio,
            has_clicks: !data.clics.is_empty(),
            cursor_baked: data.cursor_capturado,
            format: data.format.clone(),
            mp4_path: data
                .mp4_path
                .as_ref()
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().to_string()),
            sonido_pc,
            microfono,
            pico_pc,
            pico_microfono,
            subida_pc,
            previa_fallida: crate::replay::previa_fallida(&data.id),
            parada_por_disco: parada_por_disco(&data.id),
        }
    }
}

/// La captura de Windows entrega los colores al reves de como los quiere `image`.
///
/// Se da la vuelta EN EL SITIO: el fotograma ya es nuestro (acaba de llegar por el canal)
/// y copiarlo para cambiarle el orden de los bytes eran ocho megabytes mas por fotograma,
/// sesenta veces por segundo con el anillo encendido.
pub(crate) fn bgra_a_rgba_en_sitio(pixeles: &mut [u8]) {
    for pixel in pixeles.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

/// Lo mismo, copiando de `origen` a `destino` (del mismo largo) en la misma pasada. Lo usa
/// el anillo para pegar las zonas que cambian (S29).
pub(crate) fn bgra_a_rgba_copiando(origen: &[u8], destino: &mut [u8]) {
    for (o, d) in origen.chunks_exact(4).zip(destino.chunks_exact_mut(4)) {
        let v = u32::from_le_bytes([o[0], o[1], o[2], o[3]]);
        d.copy_from_slice(&dar_la_vuelta(v).to_le_bytes());
    }
}

/// B y R cambian de sitio; G y A se quedan.
#[inline(always)]
fn dar_la_vuelta(v: u32) -> u32 {
    (v & 0xFF00_FF00) | ((v & 0x0000_00FF) << 16) | ((v >> 16) & 0x0000_00FF)
}

/// Media Foundation quiere las filas al reves; la captura las entrega derechas.
///
/// Escribe en un buffer que se le presta y se reutiliza fotograma tras fotograma: reservar
/// ocho megabytes nuevos treinta veces por segundo era una parte medible de lo que
/// costaba grabar, y el codificador solo necesita los bytes mientras se los manda.
#[cfg(windows)]
fn flip_rows_en(input: &[u8], width: u32, height: u32, out: &mut Vec<u8>) {
    let stride = width as usize * 4;
    out.clear();
    out.resize(input.len(), 0);
    for y in 0..height as usize {
        let src = y * stride;
        let dst = (height as usize - 1 - y) * stride;
        if src + stride <= input.len() && dst + stride <= out.len() {
            out[dst..dst + stride].copy_from_slice(&input[src..src + stride]);
        }
    }
}

/// Lo mismo con un fotograma que solo trae las zonas que cambiaron: se pega cada una en su
/// sitio, con sus filas al reves, sobre lo que ya habia.
#[cfg(windows)]
fn pegar_zonas_al_reves(input: &[u8], zonas: &[record::delta::Parche], width: u32, height: u32, out: &mut [u8]) {
    let stride = width as usize * 4;
    for (zona, tramo) in record::delta::trozos_de_zonas(zonas) {
        let Some(pixeles) = input.get(tramo) else { return };
        let largo = zona.width as usize * 4;
        for (i, fila) in pixeles.chunks_exact(largo).enumerate() {
            let y = zona.y as usize + i;
            if y >= height as usize {
                break;
            }
            let desde = (height as usize - 1 - y) * stride + zona.x as usize * 4;
            if let Some(destino) = out.get_mut(desde..desde + largo) {
                destino.copy_from_slice(fila);
            }
        }
    }
}

/// Lo que el hilo que escribe hace con cada fotograma que llega: guardarlo y mandarlo a la
/// vista previa. Aparte del hilo para que el banco mida ESTE codigo.
#[cfg(windows)]
struct Fogon {
    ancho: u32,
    alto: u32,
    /// La pantalla puesta al dia con lo que cambia (issue #34).
    imagen: record::buffer::ImagenDelAnillo,
    /// La misma pantalla, en BGRA y con las filas al reves, que es como la quiere el
    /// codificador de la vista previa.
    dado_la_vuelta: Vec<u8>,
}

#[cfg(windows)]
impl Fogon {
    fn nuevo(ancho: u32, alto: u32) -> Self {
        Self {
            ancho,
            alto,
            imagen: record::buffer::ImagenDelAnillo::nueva(ancho, alto, None),
            dado_la_vuelta: Vec::new(),
        }
    }

    /// Devuelve si se ha escrito algo en la grabacion. Con `pintar` (los aros de clic o las
    /// teclas, si se pidieron al grabar) los fotogramas tienen que llegar enteros: lo pintado
    /// cambia aunque la pantalla no lo haga.
    fn fotograma(
        &mut self,
        frame: record::win::CapturedFrame,
        cache: &mut FrameCache,
        encoder: &mut Option<windows_capture::encoder::VideoEncoder>,
        pintar: Option<&dyn Fn(&mut Vec<u8>, u64)>,
        reciclados: &record::win::Reciclados,
    ) -> Result<bool> {
        let ts_ms = frame.ts_ms;
        if encoder.is_some() {
            match &frame.zonas {
                Some(zonas) if self.dado_la_vuelta.len() == self.ancho as usize * self.alto as usize * 4 => {
                    pegar_zonas_al_reves(&frame.bgra, zonas, self.ancho, self.alto, &mut self.dado_la_vuelta);
                }
                Some(_) => {}
                None => flip_rows_en(&frame.bgra, self.ancho, self.alto, &mut self.dado_la_vuelta),
            }
        }
        let (escrito, bufer) = match pintar {
            // Los aros y la pastilla se pintan en el fotograma que se guarda, no en la
            // pantalla: pintarlos encima del escritorio seria otra ventana transparente,
            // que ademas se colaria en cualquier otra captura.
            Some(pintar) => {
                let mut rgba = frame.bgra;
                bgra_a_rgba_en_sitio(&mut rgba);
                pintar(&mut rgba, ts_ms);
                (cache.push_rgba(&rgba, self.ancho, self.alto, ts_ms)?, rgba)
            }
            None => {
                let bufer = self.imagen.recibir(frame.bgra, frame.zonas);
                (self.imagen.guardar_en(cache, ts_ms)?, bufer)
            }
        };
        reciclados.devolver(bufer);
        if !self.dado_la_vuelta.is_empty() {
            if let Some(enc) = encoder.as_mut() {
                if let Err(error) = enc.send_frame_buffer(&self.dado_la_vuelta, ts_ms as i64 * 10_000) {
                    // Si el codificador falla, la grabacion sigue: el cache es la fuente real.
                    // La vista previa se reescribe luego, en `entregar`.
                    eprintln!("[winshotx] se ha caido la vista previa en vivo: {error}");
                    *encoder = None;
                }
            }
        }
        Ok(escrito)
    }
}

/// La parte de la region que cae en la pantalla donde cae mas de ella.
///
/// Desde el 16-nov una foto puede cruzar de una pantalla a otra, pero un video no:
/// windows-capture graba un monitor por sesion y recorta dentro de el sin mirar sus bordes, y
/// una region que se saliera grabaria lo que no es. El overlay ya no deja cruzar en video;
/// esto es por si algo (un agente, la ultima region repetida) llega cruzando igual. Sin
/// pantallas conocidas, o sin tocar ninguna, la region se queda como llega.
#[cfg_attr(not(windows), allow(dead_code))]
fn dentro_de_su_monitor(region: Rect, pantallas: &[Rect]) -> Rect {
    pantallas
        .iter()
        .filter_map(|&p| crate::capture::interseccion(region, p))
        .max_by_key(|r| u64::from(r.width) * u64::from(r.height))
        .unwrap_or(region)
}

#[cfg(windows)]
fn monitor_origin(region: Rect) -> (i32, i32) {
    let (cx, cy) = region.center();
    xcap::Monitor::from_point(cx, cy)
        .ok()
        .and_then(|m| Some((m.x().ok()?, m.y().ok()?)))
        .unwrap_or((0, 0))
}

/// El sonido va a dos sitios a la vez: al MP4 de vista previa, para poder oirlo de una
/// pieza, y a sus archivos, que son lo que se recorta al exportar. Sin los archivos, el
/// video que guarda el usuario sale mudo, porque la exportacion vuelve a codificar desde
/// los fotogramas y ahi no hay sonido ninguno.
///
/// S11 (pistas): el sonido del PC y la voz van cada uno a su WAV (`record::pistas`), en el
/// mismo reloj y del mismo largo, para poder bajar uno sin bajar el otro al guardar. La
/// vista previa en vivo sigue llevando los dos sumados, como antes.
#[cfg(windows)]
struct SalidaDeAudio {
    captura: Option<crate::record::audio::Captura>,
    pc: Option<record::pistas::EscritorWav>,
    microfono: Option<record::pistas::EscritorWav>,
    /// Donde va el WAV de la voz cuando acompanna al PC: se crea con el primer trozo que la
    /// trae. Si el microfono no se llego a abrir, no llega ninguno y no hay pista de voz.
    voz_pendiente: Option<(std::path::PathBuf, record::AudioInfo)>,
}

#[cfg(windows)]
impl SalidaDeAudio {
    fn abrir(captura: Option<crate::record::audio::Captura>, dir: &std::path::Path) -> Self {
        use record::pistas::{EscritorWav, ARCHIVO_MICROFONO, ARCHIVO_PC};
        let Some(c) = captura.as_ref() else {
            return Self { captura, pc: None, microfono: None, voz_pendiente: None };
        };
        let info = record::AudioInfo {
            channels: c.formato.canales,
            sample_rate: c.formato.muestras_por_segundo,
        };
        let crear = |nombre: &str| EscritorWav::crear(&dir.join(nombre), info).ok();
        // El maestro es el PC si se graba; si no, el maestro ES la voz y va a su archivo.
        let pc = c.fuentes.sistema.then(|| crear(ARCHIVO_PC)).flatten();
        let microfono = (!c.fuentes.sistema && c.fuentes.microfono)
            .then(|| crear(ARCHIVO_MICROFONO))
            .flatten();
        let voz_pendiente = (c.fuentes.sistema && c.fuentes.microfono)
            .then(|| (dir.join(ARCHIVO_MICROFONO), info));
        Self { captura, pc, microfono, voz_pendiente }
    }

    fn formato(&self) -> Option<crate::record::audio::Formato> {
        self.captura.as_ref().map(|c| c.formato)
    }

    /// Al pulsar «parar»: deja de oír ya. Lo oído hasta ahora sigue en el canal y lo
    /// recoge `volcar`, así que no se pierde nada de lo grabado, pero tampoco entra lo que
    /// suene mientras el escritor termina su cola de fotogramas.
    fn dejar_de_oir(&self) {
        if let Some(captura) = self.captura.as_ref() {
            captura.avisar();
        }
    }

    /// Lo que haya sonado desde la ultima vez: a sus archivos y, si sigue vivo, al
    /// codificador de la vista previa. Si el codificador falla, el sonido se queda fuera de
    /// la vista previa pero la imagen sigue y los archivos tambien: el video exportado
    /// saldra con sonido.
    fn volcar(&mut self, encoder: &mut Option<windows_capture::encoder::VideoEncoder>) {
        let Some(captura) = self.captura.as_ref() else { return };
        while let Ok(trozo) = captura.trozos.try_recv() {
            let maestro = crate::record::audio::a_pcm16(&trozo.datos);
            let voz = trozo.voz.as_deref().map(crate::record::audio::a_pcm16);
            if captura.fuentes.sistema {
                if let Some(wav) = self.pc.as_mut() {
                    wav.escribir(&maestro);
                }
                if let Some(voz) = voz.as_ref() {
                    if let Some((ruta, info)) = self.voz_pendiente.take() {
                        self.microfono = record::pistas::EscritorWav::crear(&ruta, info).ok();
                    }
                    if let Some(wav) = self.microfono.as_mut() {
                        wav.escribir(voz);
                    }
                }
            } else if let Some(wav) = self.microfono.as_mut() {
                // Sin el PC, el maestro ES la voz.
                wav.escribir(&maestro);
            }
            let Some(codificador) = encoder.as_mut() else { continue };
            let para_oir = match voz {
                Some(_) => crate::record::audio::a_pcm16(&trozo.mezcla()),
                None => maestro,
            };
            if codificador
                .send_audio_buffer(&para_oir, trozo.desde_el_inicio)
                .is_err()
            {
                *encoder = None;
            }
        }
    }

    /// Para la captura, vacia lo ultimo y dice que sonido hay y en que archivos. Decir que
    /// lo hay sin un byte dejaria al exportador buscando un archivo vacio.
    fn cerrar(
        mut self,
        encoder: &mut Option<windows_capture::encoder::VideoEncoder>,
    ) -> (Option<record::AudioInfo>, Option<crate::contrato::PistasGrabadas>) {
        use record::pistas::{ARCHIVO_MICROFONO, ARCHIVO_PC};
        self.volcar(encoder);
        let Some(captura) = self.captura.take() else { return (None, None) };
        let formato = captura.formato;
        captura.parar();
        // Las dos a la vez: el eco de los altavoces fuera del micrófono, y el PC subido si
        // llegó casi mudo (`pistas::cerrar_las_dos`).
        let cerradas = record::pistas::cerrar_las_dos(self.pc.take(), self.microfono.take());
        let pistas = crate::contrato::PistasGrabadas {
            sistema: cerradas.pc.map(|_| ARCHIVO_PC.to_string()),
            microfono: cerradas.microfono.map(|_| ARCHIVO_MICROFONO.to_string()),
            pico_sistema: cerradas.pc.map(|(pico, _)| pico),
            pico_microfono: cerradas.microfono,
            subida_sistema: cerradas.pc.and_then(|(_, subida)| subida),
        };
        if pistas.sistema.is_none() && pistas.microfono.is_none() {
            return (None, None);
        }
        let info = record::AudioInfo {
            channels: formato.canales,
            sample_rate: formato.muestras_por_segundo,
        };
        (Some(info), Some(pistas))
    }
}

// S12 (cámara antes): la webcam se enciende antes de grabar, y se la espera.

/// Lo más que se espera a que la webcam dé su primera imagen antes de empezar a grabar,
/// contado desde que se enciende. La Insta360 Link 2 Pro de Munito tarda unos 2 s (1977 y
/// 2093 ms, 12 de noviembre de 2026). Una que tarde más no para la grabación: se graba sin
/// esperarla más, y su cara entra cuando llegue, con su desfase.
pub const TOPE_DE_LA_CAMARA: Duration = Duration::from_secs(3);

/// Cuánto se retrasa el arranque de una grabación por la marimba y la cámara. Se esperan A LA
/// VEZ (la cámara se enciende antes de que suene la marimba), así que manda la que más tarde;
/// y la cámara, como mucho `TOPE_DE_LA_CAMARA`. `marimba` es lo que dura su espera (cero si
/// no se espera, ver `sonido::AlEmpezar`), y `camara`, lo que tarda en dar su primera imagen o
/// en fallar: `None` si no se graba cámara.
pub fn retraso_al_empezar(marimba: Duration, camara: Option<Duration>) -> Duration {
    marimba.max(camara.map_or(Duration::ZERO, |c| c.min(TOPE_DE_LA_CAMARA)))
}

/// Lo que se espera todavía a la cámara cuando ya ha acabado la marimba, a los `pasado` de
/// encenderla: lo que falte hasta el retraso de una cámara que no llegara nunca. Si da su
/// imagen (o falla) antes, se deja de esperar en ese momento, y el arranque se retrasa
/// `retraso_al_empezar`.
pub fn falta_por_la_camara(pasado: Duration) -> Duration {
    retraso_al_empezar(pasado, Some(Duration::MAX)).saturating_sub(pasado)
}

/// Hay una grabación arrancando: esperando a la marimba y a la cámara, todavía sin estar en
/// `state.recording`. Sin esto, una segunda podría arrancar en ese rato (hasta
/// `TOPE_DE_LA_CAMARA`) y quitarle el sitio a la primera, que se quedaría grabando, con la
/// luz de la cámara encendida, sin nada que la pare.
static ARRANCANDO: AtomicBool = AtomicBool::new(false);

struct Arrancando;

impl Arrancando {
    /// `None` si ya hay otra arrancando.
    fn tomar() -> Option<Self> {
        ARRANCANDO
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for Arrancando {
    fn drop(&mut self) {
        ARRANCANDO.store(false, Ordering::Release);
    }
}

/// Arranca la grabacion de la region: cache sin perdida para editar y MP4 de
/// referencia para que el editor pueda reproducir sin decodificar nada a mano.
#[cfg(windows)]
pub fn start(app: &AppHandle, region: Rect, options: RecordOptions) -> Result<SessionInfo> {

    use crate::record::win::{self, CaptureFlags};

    let state = app.state::<AppState>();
    // S12 (cámara antes): hasta que la grabación queda en `state.recording` pasan hasta
    // `TOPE_DE_LA_CAMARA`, y en ese rato `is_recording` todavía dice que no.
    let Some(_arrancando) = Arrancando::tomar() else {
        return Err(AppError::Msg("ya hay una grabación arrancando".into()));
    };
    if state.is_recording() {
        return Err(AppError::Msg("ya hay una grabación en curso".into()));
    }

    windows_mgr::close_overlays(app);
    // Una grabacion de pantalla se queda en una pantalla (ver `dentro_de_su_monitor`). La de
    // una ventana no: Windows graba la ventana entera, este donde este.
    let region = if options.window.filter(|h| *h != 0).is_none() {
        let pantallas: Vec<Rect> = crate::capture::monitors()
            .map(|m| m.iter().map(|m| Rect { x: m.x, y: m.y, width: m.width, height: m.height }).collect())
            .unwrap_or_default();
        dentro_de_su_monitor(region, &pantallas)
    } else {
        region
    };
    let region = region.to_even();
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let dir = state.session_dir(&id);
    std::fs::create_dir_all(&dir)?;
    // Lo de S2 sale de los ajustes y no de `options`: lo arma el overlay, y la tecla de zoom
    // y la cámara no son de cada grabación sino de quien graba.
    let (tecla_zoom, nombres_de_teclas, camara_pedida) = {
        let ajustes = state.settings.read();
        (
            crate::record::teclas::TeclaZoom::de_atajo(&ajustes.zoom_shortcut),
            // La pastilla va dentro del vídeo: se escribe ya en el idioma de la app.
            crate::record::teclas::Nombres::de(ajustes.language),
            // S15 (agente): `options.camara` manda si viene.
            options
                .camara
                .unwrap_or(ajustes.record_camera)
                .then(|| ajustes.camera_device.clone()),
        )
    };
    // S12 (cámara antes): la webcam se enciende LO PRIMERO, antes de la marimba, y lee y tira
    // imágenes en su hilo hasta que se le manda grabar. Encender una cámara tarda (la de
    // Munito, unos 2 s), y si se encendía a la vez que la pantalla, la cara salía quieta en su
    // primera imagen todo ese rato.
    let encendida_en = Instant::now();
    let mut camara = camara_pedida
        .map(|dispositivo| crate::record::camara::Encendida::encender(dispositivo, &dir));
    // S10 (sonidos): la marimba de empezar, ANTES de abrir nada que la pueda grabar (el
    // sonido del sistema se graba de lo que sale por los altavoces, y el micro la oye). Si se
    // graba sonido, esto espera a que acabe.
    crate::platform::sonido::sonar_al_empezar(crate::platform::sonido::al_empezar(
        // S15 (agente): `options.marimba` manda si viene.
        options
            .marimba
            .unwrap_or_else(|| state.settings.read().sonido_al_empezar),
        options.audio || options.microphone,
    ));
    // S12 (cámara antes): y la pantalla, el sonido y el reloj no arrancan hasta que la cámara
    // da su primera imagen. Las dos esperas van a la vez (`retraso_al_empezar`): aquí solo
    // queda lo que falte de la cámara, y como mucho hasta `TOPE_DE_LA_CAMARA` desde que se
    // encendió. Si no la da para entonces, se graba igual y entra cuando llegue.
    if let Some(camara) = camara.as_mut() {
        let marimba = encendida_en.elapsed();
        let estado = camara.esperar_imagen(falta_por_la_camara(marimba));
        eprintln!(
            "[winshotx] la cámara a los {} ms de encenderla: {estado:?} (la marimba, {} ms)",
            encendida_en.elapsed().as_millis(),
            marimba.as_millis()
        );
    }

    let fps = options.fps.clamp(5, 60);
    let origin = monitor_origin(region);
    // Grabar UNA ventana es otro camino desde aqui abajo: se le pide a Windows esa ventana
    // y no un trozo de pantalla, asi que lo que pase por delante no sale.
    let ventana = options.window.filter(|h| *h != 0);

    let session_seed = SessionData {
        id: id.clone(),
        dir: dir.clone(),
        region,
        fps,
        format: options.format.clone(),
        has_audio: false, // se pone a cierto abajo, si el altavoz llega a abrirse
        width: region.width,
        height: region.height,
        mp4_path: Some(dir.join("preview.mp4")),
        audio: None,
        clics: Vec::new(),
        teclas: Vec::new(),
        cursor: Vec::new(),
        // El puntero de Windows NUNCA va cocido en los fotogramas: se anota por donde va
        // (cada 16 ms, con su imagen de verdad) y el editor lo dibuja al exportar del
        // tamanno que se quiera. Cocido salia pequenno, no se podia agrandar, y al
        // encender el dibujado se veian dos. Munir, 11 de septiembre de 2026: «luego pones
        // tu uno encima y luego se ven dos cursores».
        cursor_capturado: false,
        formas: Vec::new(),
        punteros: Vec::new(),
        cambios_puntero: Vec::new(),
        marcas_zoom: Vec::new(),
        camara: None,
        escritura: Vec::new(),
        pistas: None,
        frames: Vec::new(),
    };

    let stop = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    let descartar = Arc::new(AtomicBool::new(false));
    let paused_ms = Arc::new(AtomicU64::new(0));
    // El cero del reloj: el mismo para los fotogramas, el raton y la barra.
    let reloj_inicio = Instant::now();
    let frames_counter = Arc::new(AtomicU64::new(0));
    let bytes_counter = Arc::new(AtomicU64::new(0));

    // El altavoz se abre ANTES de arrancar el hilo que escribe: hay que saber a que
    // frecuencia y con cuantos canales suena para configurar el codificador, y eso no se
    // puede cambiar a mitad del MP4. Si no se puede abrir, se graba sin sonido y se dice:
    // quedarse sin grabacion por no tener altavoz seria mucho peor.
    let fuentes = crate::record::audio::Fuentes {
        sistema: options.audio,
        microfono: options.microphone,
    };
    let audio = if fuentes.ninguna() {
        None
    } else {
        match crate::record::audio::empezar(fuentes, pause.clone()) {
            Ok(captura) => Some(captura),
            Err(error) => {
                eprintln!("[winshotx] sin sonido: {error}");
                None
            }
        }
    };
    let cabecera = Cabecera {
        format: options.format.clone(),
        audio: audio.is_some() && fuentes.sistema,
        microphone: audio.is_some() && fuentes.microfono,
    };

    let (sender, receiver) = record::cola::con_tope::<win::CapturedFrame>(record::cola::TOPE);
    let medidas = Arc::new(win::Medidas::default());
    let medidas_escritor = medidas.clone();
    let writer_frames = frames_counter.clone();
    let writer_bytes = bytes_counter.clone();
    let writer_stop = stop.clone();
    let fin_ms = Arc::new(AtomicU64::new(0));
    let writer_fin = fin_ms.clone();
    let writer_descartar = descartar.clone();
    let sin_sitio = Arc::new(AtomicBool::new(false));
    let writer_sin_sitio = sin_sitio.clone();
    // Los bufers de fotograma van y vuelven entre la captura y este hilo: reservar ocho
    // megabytes nuevos treinta veces por segundo era lo mas caro de cada fotograma.
    let reciclados = win::Reciclados::default();
    let reciclados_escritor = reciclados.clone();
    let marcar_clics = options.highlight_clicks;
    let marcar_teclas = options.highlight_keys;
    // El raton y el teclado se miran en su propio hilo, con el mismo reloj que los
    // fotogramas, y no una vez por fotograma: sin el cursor cocido, una pantalla quieta no
    // manda fotogramas aunque el raton se mueva, y el rastro se quedaba sin puntos.
    let muestreador = crate::record::anotador::Muestreador::empezar(
        // Con una ventana, el anotador mide desde ELLA: si se mueve mientras se graba,
        // los aros de clic y el rastro del raton la siguen en vez de quedarse donde
        // estaba al empezar.
        crate::record::anotador::Anotador::con_ventana(region, ventana, marcar_clics, marcar_teclas)
            .con_tecla_zoom(tecla_zoom)
            .con_nombres(nombres_de_teclas),
        crate::record::anotador::Reloj {
            start: reloj_inicio,
            paused_ms: paused_ms.clone(),
        },
        pause.clone(),
    );
    // La webcam, ya encendida, empieza a guardar en su archivo con el mismo reloj: lo que
    // sacó antes del cero no entra (`camara::Toma`).
    let camara = camara.map(|camara| {
        camara.grabar(
            crate::record::anotador::Reloj {
                start: reloj_inicio,
                paused_ms: paused_ms.clone(),
            },
            pause.clone(),
        )
    });
    let writer = std::thread::spawn(move || -> Result<SessionData> {
        let mut session = session_seed;
        session.has_audio = audio.is_some();
        let (width, height) = (session.width, session.height);
        let mut cache = FrameCache::new(&session.dir)?;
        let mut salida = SalidaDeAudio::abrir(audio, &session.dir);
        let mut encoder = build_preview_encoder(&session, salida.formato());
        let pintar_al_vuelo = marcar_clics || marcar_teclas;
        let mut last_ts = 0u64;
        let mut fogon = Fogon::nuevo(width, height);
        let pintar = |rgba: &mut Vec<u8>, ts_ms: u64| {
            muestreador.anotador().lock().pintar(rgba, width, height, ts_ms);
        };

        // El fin de la grabacion no puede depender de que el canal se cierre: si la
        // pantalla esta quieta no llegan fotogramas y el hilo se quedaria esperando.
        let mut parado = false;
        loop {
            // Al pulsar «parar», el sonido y la cámara se paran YA, no cuando este hilo acabe
            // su cola de fotogramas: con el escritor atrasado (en el modo desarrollo, 28 s
            // tras una grabación de 9) las dos pistas y la cámara seguían grabando todo ese
            // rato, con la luz de la cámara encendida (12-nov-2026).
            if !parado && writer_stop.load(Ordering::Relaxed) {
                salida.dejar_de_oir();
                if let Some(camara) = camara.as_ref() {
                    camara.avisar();
                }
                parado = true;
            }
            let frame = match receiver.recv_timeout(Duration::from_millis(200)) {
                Ok(frame) => frame,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if writer_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    // Con la pantalla quieta no llegan fotogramas, pero el sonido sigue:
                    // se vuelca aqui para que no se acumule en memoria hasta el siguiente.
                    salida.volcar(&mut encoder);
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };
            last_ts = frame.ts_ms;
            let pintar = pintar_al_vuelo.then_some(&pintar as &dyn Fn(&mut Vec<u8>, u64));
            match fogon.fotograma(frame, &mut cache, &mut encoder, pintar, &reciclados_escritor) {
                Ok(true) => {
                    writer_frames.store(cache.frame_count() as u64, Ordering::Relaxed);
                    writer_bytes.store(cache.bytes_written(), Ordering::Relaxed);
                }
                Ok(false) => {}
                Err(error) => {
                    // El disco se ha llenado antes de que el vigia parase (`disco::Vigia`): lo
                    // llena otro programa, o va mas deprisa de lo que se mira. Aqui se acaba, y
                    // lo de atras se guarda como si se hubiera pulsado «parar»; antes este error
                    // se llevaba el hilo por delante, y con el la grabacion entera.
                    eprintln!("[winshotx] no se puede seguir escribiendo la grabación: {error}");
                    writer_sin_sitio.store(true, Ordering::Relaxed);
                    break;
                }
            }
            salida.volcar(&mut encoder);
        }
        // La captura puede estar esperando sitio en la cola: ya no hace falta que espere.
        drop(receiver);
        eprintln!("[winshotx] {}", medidas_escritor.resumen());
        // Sin sitio, lo primero que se suelta es la vista previa: se rehace de los fotogramas.
        if writer_sin_sitio.load(Ordering::Relaxed) {
            encoder = None;
            if let Some(previa) = session.mp4_path.take() {
                let _ = std::fs::remove_file(previa);
            }
        }
        // La cámara se avisa ya, y va cerrando su archivo mientras aquí se cierra el resto.
        if let Some(camara) = camara.as_ref() {
            camara.avisar();
        }

        // Cuanto se grabo de verdad, y NO el instante del ultimo fotograma: Windows no manda
        // ninguno mientras la pantalla no cambia, y con el final quieto el video se cortaba
        // donde llego el ultimo. `fin_ms` es el reloj de la barra en el momento de parar
        // (sin pausas, tambien la que estuviera en marcha). Si la captura se corto sola y
        // nadie paro, vale 0 y manda el ultimo fotograma, como antes.
        let grabado_ms = writer_fin.load(Ordering::Relaxed).max(last_ts);

        // La vista previa en vivo tambien acaba donde acaba lo grabado: el ultimo fotograma
        // se le manda otra vez en ese instante, igual que hace `mp4::encode` al exportar,
        // porque Media Foundation solo sabe cuando EMPIEZA cada uno.
        if grabado_ms > last_ts && !fogon.dado_la_vuelta.is_empty() {
            if let Some(enc) = encoder.as_mut() {
                if let Err(error) = enc.send_frame_buffer(&fogon.dado_la_vuelta, grabado_ms as i64 * 10_000)
                {
                    eprintln!("[winshotx] la vista previa no ha podido cerrar el final: {error}");
                }
            }
        }

        (session.audio, session.pistas) = salida.cerrar(&mut encoder);
        session.has_audio = session.audio.is_some();
        let vista_previa_cerrada = encoder.take().is_some_and(|enc| enc.finish().is_ok());
        if !vista_previa_cerrada {
            session.mp4_path = None;
        }

        session.frames = cache.finish(grabado_ms, session.fps)?;
        let anotaciones = muestreador.terminar();
        session.clics = anotaciones.clics;
        session.teclas = anotaciones.teclas;
        session.cursor = anotaciones.cursor;
        session.formas = anotaciones.formas;
        session.cambios_puntero = anotaciones.cambios_puntero;
        session.marcas_zoom = anotaciones.marcas_zoom;
        session.escritura = anotaciones.escritura;
        // La cámara se espera aquí, antes de mirar si se descarta: si no, su hilo seguiría
        // escribiendo en una carpeta que se está borrando.
        if let Some(pista) = camara.and_then(crate::record::camara::Grabadora::terminar) {
            let primer_fotograma = session.frames.first().map_or(0, |f| f.timestamp_ms);
            session.camara = Some(crate::contrato::CamaraGrabada {
                archivo: pista.archivo,
                ancho: pista.ancho,
                alto: pista.alto,
                desfase_ms: crate::record::camara::desfase(pista.primer_ms, primer_fotograma),
            });
        }
        // Las imagenes de los punteros, a disco: son lo que el exportador y la vista
        // previa dibujan. Una que no se pueda escribir se queda fuera y se dibuja la
        // flecha en su lugar, que es mejor que perder la grabacion.
        for (id, p) in anotaciones.punteros.iter().enumerate() {
            let archivo = session.dir.join(format!("cursor-{id}.png"));
            if crate::encode::png::save_fast(&p.imagen, &archivo).is_ok() {
                session.punteros.push(record::PunteroGrabado {
                    id: id as u32,
                    ancho: p.imagen.width(),
                    alto: p.imagen.height(),
                    caliente: p.caliente,
                    archivo: archivo.to_string_lossy().to_string(),
                });
            }
        }
        if writer_descartar.load(Ordering::Relaxed) {
            return Ok(session);
        }
        // Las miniaturas de la tira NO se hacen aqui: son lo que mas tarda al parar (una
        // por fotograma) y el editor no las necesita para abrir. Se hacen despues, con el
        // editor ya delante, y la tira se rellena cuando llegan. Ver `entregar`.
        session.persist_como_sea()?;
        Ok(session)
    });

    let flags_base = CaptureFlags {
        sender,
        crop: (0, 0, 0, 0),
        stop: stop.clone(),
        pause: pause.clone(),
        paused_ms: paused_ms.clone(),
        fps: 0,
        medidas,
        start: reloj_inicio,
        reciclados,
        // Issue #34: como el anillo, solo se lee de la tarjeta lo que cambia. Menos cuando los
        // aros o las teclas se pintan al grabar: se animan aunque debajo no cambie nada.
        solo_cambios: !(marcar_clics || marcar_teclas),
        video: None,
    };
    let control = match ventana {
        Some(hwnd) => win::start_window(hwnd, false, fps, flags_base)?,
        None => win::start(region, origin, false, fps, flags_base)?,
    };

    // El marco alrededor de lo que se graba, y si es una ventana, que la siga. Que no se
    // pueda abrir no impide grabar.
    let abierto = match ventana {
        Some(hwnd) => crate::platform::marco::Marco::abrir_en_ventana(region, escala_del_marco(region), hwnd),
        None => crate::platform::marco::Marco::abrir(region, escala_del_marco(region)),
    };
    let marco = match abierto {
        Ok(marco) => Some(marco),
        Err(error) => {
            eprintln!("[winshotx] sin marco alrededor de la grabacion: {error}");
            None
        }
    };

    let recording = RecordingState {
        // S15 (agente)
        id: id.clone(),
        started: reloj_inicio,
        stop: stop.clone(),
        pause: pause.clone(),
        paused_ms: paused_ms.clone(),
        pause_started: parking_lot::Mutex::new(None),
        fin_ms,
        frames: frames_counter,
        bytes: bytes_counter,
        cabecera,
        control: Some(control),
        marco,
        descartar,
        barra: None,
        writer: Some(writer),
    };

    let info = SessionInfo {
        id: id.clone(),
        region,
        fps,
        frame_count: 0,
        duration_ms: 0,
        has_audio: false,
        // Todavia no se ha pulsado nada: esto es lo que se devuelve al EMPEZAR a grabar.
        has_clicks: false,
        cursor_baked: false,
        format: options.format,
        mp4_path: None,
        sonido_pc: None,
        microfono: None,
        pico_pc: None,
        pico_microfono: None,
        subida_pc: None,
        previa_fallida: false,
        parada_por_disco: false,
    };

    *state.recording.lock() = Some(recording);
    // El menu de la bandeja, si estaba abierto, se queda fuera del video desde el primer
    // fotograma. El que se abra DESPUES lo resuelve el propio menu al ensennarse.
    crate::tray_menu::fuera_de_la_grabacion(app, true);
    crate::miniatura::fuera_de_la_grabacion(true);
    match windows_mgr::open_recorder(app, region) {
        Ok(label) => {
            if let Some(recording) = state.recording.lock().as_mut() {
                recording.barra = Some(label);
            }
        }
        Err(error) => eprintln!("no se ha podido abrir la barra de grabacion: {error}"),
    }
    spawn_ticker(app.clone(), stop, vigilar_el_disco(id, &dir, region, fps, sin_sitio));
    Ok(info)
}

/// La escala de la pantalla donde cae el centro de la zona: el marco mide lo mismo a la
/// vista en una pantalla al 100 % que en una al 150 %. Si la zona cruza dos pantallas con
/// distinto escalado, manda la del centro: un marco con un lado mas gordo que otro se ve roto.
#[cfg(any(windows, target_os = "linux"))]
fn escala_del_marco(region: Rect) -> f64 {
    let (cx, cy) = region.center();
    windows_mgr::monitor_de(cx, cy)
        .map(|m| m.escala)
        .unwrap_or(1.0)
}

#[cfg(target_os = "linux")]
mod linux;

/// En Linux los fotogramas salen de X11 o del portal de Wayland: ver `recorder/linux.rs`.
#[cfg(target_os = "linux")]
pub fn start(app: &AppHandle, region: Rect, options: RecordOptions) -> Result<SessionInfo> {
    linux::start(app, region, options)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn start(_app: &AppHandle, _region: Rect, _options: RecordOptions) -> Result<SessionInfo> {
    Err(AppError::Unsupported)
}

#[cfg(windows)]
fn build_preview_encoder(
    session: &SessionData,
    audio: Option<crate::record::audio::Formato>,
) -> Option<windows_capture::encoder::VideoEncoder> {
    use windows_capture::encoder::{
        AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
        VideoSettingsSubType,
    };

    let path = session.mp4_path.as_ref()?;
    // Un trozo diminuto no lo codifica Media Foundation (ver `mp4::medida_que_acepta`), y
    // el codificador en vivo no puede agrandarlo: recibe los fotogramas tal cual salen de
    // la pantalla. Se deja para despues, que es cuando se puede escalar.
    if crate::encode::mp4::medida_que_acepta(session.width, session.height)
        != (session.width, session.height)
    {
        eprintln!(
            "[winshotx] {}x{} es demasiado pequenno para el codificador en vivo: la vista previa se escribe al terminar",
            session.width, session.height
        );
        return None;
    }
    let options = crate::encode::mp4::Mp4Options {
        width: session.width,
        height: session.height,
        fps: session.fps,
        quality: 75,
    };
    VideoEncoder::new(
        VideoSettingsBuilder::new(session.width, session.height)
            .sub_type(VideoSettingsSubType::H264)
            .frame_rate(session.fps)
            .bitrate(options.bitrate()),
        match audio {
            // El codificador recibe enteros de 16 bits, no la coma flotante que da el
            // mezclador: la conversion la hace `audio::a_pcm16` antes de entregarlo.
            Some(formato) => AudioSettingsBuilder::default()
                .channel_count(u32::from(formato.canales))
                .sample_rate(formato.muestras_por_segundo)
                .bit_per_sample(16)
                .disabled(false),
            None => AudioSettingsBuilder::default().disabled(true),
        },
        ContainerSettingsBuilder::default(),
        path,
    )
    .inspect_err(|error| {
        // Sin esto, una grabacion sin vista previa no dejaba ni una linea: el editor abria
        // con el play apagado y no habia forma de saber por que.
        eprintln!("[winshotx] sin vista previa en vivo ({}x{} a {} fps): {error}",
            session.width, session.height, session.fps);
    })
    .ok()
}

/// Lo que la barra tiene que ensennar ahora mismo.
fn tick_de(recording: &RecordingState, saving: bool) -> RecordingTick {
    RecordingTick {
        elapsed_ms: recording.elapsed_ms(),
        frames: recording.frames.load(Ordering::Relaxed),
        bytes: recording.bytes.load(Ordering::Relaxed),
        paused: recording.pause.load(Ordering::Relaxed),
        saving,
        format: recording.cabecera.format.clone(),
        audio: recording.cabecera.audio,
        microphone: recording.cabecera.microphone,
        disco_queda_ms: None,
    }
}

/// Lo que hace falta para parar una grabacion antes de que el disco se la lleve.
struct ElDisco {
    id: String,
    vigia: record::disco::Vigia,
    /// Lo pone el escritor si llega a fallarle una escritura.
    sin_sitio: Arc<AtomicBool>,
}

#[cfg(any(windows, target_os = "linux"))]
fn vigilar_el_disco(id: String, dir: &std::path::Path, region: Rect, fps: u32, sin_sitio: Arc<AtomicBool>) -> ElDisco {
    let mp4 = crate::encode::mp4::Mp4Options { width: region.width, height: region.height, fps, quality: 75 };
    ElDisco { id, vigia: record::disco::Vigia::nuevo(dir, mp4.bitrate()), sin_sitio }
}

/// Se emite directamente a la barra: un emit global tropieza con las ventanas recien
/// cerradas y el aviso se pierde por el camino.
fn avisar_barra(app: &AppHandle, tick: RecordingTick) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(windows_mgr::RECORDER_PREFIX) {
            let _ = window.emit(EVENT_TICK, tick.clone());
        }
    }
}

fn spawn_ticker(app: AppHandle, stop: Arc<AtomicBool>, mut disco: ElDisco) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let tick = {
                let state = app.state::<AppState>();
                let guard = state.recording.lock();
                guard.as_ref().map(|recording| tick_de(recording, false))
            };
            let Some(mut tick) = tick else { break };
            let queda = disco.vigia.mirar(tick.elapsed_ms, tick.bytes);
            if queda == record::disco::Disco::Lleno || disco.sin_sitio.load(Ordering::Relaxed) {
                parar_por_disco(&app, &disco.id);
                break;
            }
            tick.disco_queda_ms = queda.queda_ms();
            avisar_barra(&app, tick);
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Para la captura y espera a que el escritor termine. **Tarda**: al final el escritor
/// hace las miniaturas de todos los fotogramas, que con un minuto de grabacion son unos
/// segundos. Por eso nadie llama a esto desde el hilo principal: ver `stop`.
fn terminar(mut recording: RecordingState) -> Result<SessionData> {
    // Lo grabado se apunta ANTES de avisar al escritor: en cuanto ve `stop` puede cerrar,
    // y tiene que encontrarse ya la duracion buena. `elapsed_ms` descuenta tambien la
    // pausa que siga en marcha, que es lo que pasa al parar en pausa.
    recording.fin_ms.store(recording.elapsed_ms(), Ordering::Relaxed);
    recording.stop.store(true, Ordering::Relaxed);

    // Parar la captura puede tardar en devolver el control; se hace aparte para que
    // el editor no dependa de ello.
    #[cfg(windows)]
    if let Some(control) = recording.control.take() {
        std::thread::spawn(move || {
            let _ = control.stop();
        });
    }
    // El marco se quita ya: lo que viene ahora es guardar, y un marco encima de un
    // escritorio que ya no se graba dice lo contrario de lo que pasa.
    #[cfg(any(windows, target_os = "linux"))]
    drop(recording.marco.take());

    let writer = recording
        .writer
        .take()
        .ok_or_else(|| AppError::Msg("la grabación no tenía escritor".into()))?;
    writer
        .join()
        .map_err(|_| AppError::Msg("el hilo de escritura se ha caído".into()))?
}

/// Para la grabacion y vuelve enseguida. Lo que tarda (las miniaturas, abrir el editor o
/// guardar el archivo) pasa en otro hilo.
///
/// **Vuelve enseguida a proposito.** Esto lo llama el atajo global, y el manejador del
/// atajo corre en el hilo principal: mientras esperaba a las miniaturas, la aplicacion
/// entera se quedaba clavada, la barra incluida, sin ensennar ni que se estaba guardando.
/// Ahora la barra recibe un ultimo tick con `saving` y se queda diciendo «Guardando…»
/// hasta que se cierra sola.
pub fn stop(app: &AppHandle) -> Result<()> {
    parar(app, None)
}

/// Para la grabacion `id` porque se acaba el disco, y la guarda como si la hubiera parado quien
/// graba. Va siempre al editor, aunque en los ajustes este apagado: ahi se dice por que se paro,
/// y se puede elegir otro disco donde guardarla. La de un agente la recoge su siguiente `stop`.
fn parar_por_disco(app: &AppHandle, id: &str) {
    eprintln!("[winshotx] el disco se está llenando: se para la grabación {id}");
    PARADAS_POR_DISCO.lock().push(id.to_string());
    #[cfg(any(windows, target_os = "linux"))]
    if crate::agente::parar_la_del_agente(app, id) {
        return;
    }
    if let Err(error) = parar(app, Some(id)) {
        // La acaba de parar quien graba, a la vez: no fue el disco.
        PARADAS_POR_DISCO.lock().retain(|p| p != id);
        eprintln!("[winshotx] ya estaba parada: {error}");
    }
}

/// `por_disco` es la grabacion que se para porque falta sitio, y solo esa: en lo que se mira el
/// disco puede haber empezado otra.
fn parar(app: &AppHandle, por_disco: Option<&str>) -> Result<()> {
    let state = app.state::<AppState>();
    let recording = {
        let mut guard = state.recording.lock();
        if por_disco.is_some_and(|id| guard.as_ref().is_some_and(|r| r.id != id)) {
            return Err(AppError::NoRecording);
        }
        guard.take()
    };
    let Some(recording) = recording else {
        return Err(AppError::NoRecording);
    };
    avisar_barra(app, tick_de(&recording, true));
    crate::tray_menu::fuera_de_la_grabacion(app, false);
    crate::miniatura::fuera_de_la_grabacion(false);
    #[cfg(target_os = "linux")]
    crate::tray::al_cambiar_la_grabacion(app);
    let open_editor = por_disco.is_some() || state.settings.read().open_editor_after_recording;
    let barra = recording.barra.clone();

    let handle = app.clone();
    std::thread::spawn(move || match terminar(recording) {
        Ok(session) if session.frames.is_empty() => {
            eprintln!("no se ha capturado ningún fotograma; prueba a bajar los fps");
            let _ = std::fs::remove_dir_all(&session.dir);
            cerrar_esta_barra(&handle, barra.as_deref());
        }
        Ok(session) => entregar(&handle, session, open_editor, barra.as_deref()),
        Err(error) => {
            eprintln!("fallo al parar: {error}");
            // La barra es always-on-top y no tiene aspa: si esto se fuera sin cerrarla,
            // se quedaria encima de todo y no habria forma de quitarla.
            cerrar_esta_barra(&handle, barra.as_deref());
        }
    });
    Ok(())
}

/// La barra de esta grabacion y solo esa. Si no se sabe cual era, todas: mejor cerrar una
/// de mas que dejar una siempre encima sin aspa.
fn cerrar_esta_barra(app: &AppHandle, barra: Option<&str>) {
    match barra {
        Some(label) => windows_mgr::close_recorder_label(app, label),
        None => windows_mgr::close_recorder(app),
    }
}

/// A donde va una grabacion ya terminada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destino {
    /// Al editor.
    Editor,
    /// Directa a la carpeta de siempre, sin abrir nada.
    Carpeta,
}

/// A donde va una grabacion ya terminada.
///
/// Con el editor apagado en los ajustes se guarda sola. Menos un video en un equipo que no
/// puede escribir MP4 (en Linux, cuando falta el codificador de H.264 del sistema; en un
/// AppImage, casi siempre): ahi guardarla fallaba, y la grabacion se quedaba en la carpeta
/// temporal, sin archivo, sin aviso y sin forma de volver a ella. Esa va al editor, que dice
/// que falta y deja guardarla como GIF. `hay_mp4` solo se mira cuando decide algo.
fn destino(abrir_editor: bool, formato: &str, hay_mp4: impl FnOnce() -> bool) -> Destino {
    if abrir_editor || (formato != "gif" && !hay_mp4()) {
        Destino::Editor
    } else {
        Destino::Carpeta
    }
}

/// Si este equipo puede escribir un MP4. En Windows, siempre.
fn hay_mp4() -> bool {
    #[cfg(target_os = "linux")]
    {
        crate::encode::gst::codificadores().video.is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// Lo que pasa con la grabacion ya terminada: al editor, o directa a la carpeta.
///
/// Corre en un hilo neutral: tocar ventanas desde el hilo del atajo bloquea el bucle de
/// eventos, y desde el de un comando tambien puede.
fn entregar(app: &AppHandle, session: SessionData, open_editor: bool, barra: Option<&str>) {
    let state = app.state::<AppState>();
    state
        .sessions
        .write()
        .insert(session.id.clone(), session.clone());
    cerrar_esta_barra(app, barra);

    if destino(open_editor, &session.format, hay_mp4) == Destino::Editor {
        if !open_editor {
            eprintln!("[grabar] este equipo no puede escribir MP4: la grabación se abre en el editor");
        }
        // Al lado del que haya: puede ser una foto hecha durante esta misma grabación.
        if let Err(error) = al_editor(app, &session, true) {
            eprintln!("no se ha podido abrir el editor: {error}");
        }
    } else {
        // Sin editor, la grabacion se guarda sola en la carpeta de siempre, con los mismos
        // ajustes con los que abre el editor. Antes se quedaba en la carpeta temporal, sin
        // archivo, sin aviso y sin forma de volver a ella: el ajuste decia «dejarla
        // guardada» y lo que hacia era perderla.
        let con_sonido = state.settings.read().play_sound;
        match crate::exporter::export(app, peticion_por_defecto(&session)) {
            Ok(resultado) => {
                if con_sonido {
                    crate::platform::sonido::obturador();
                }
                eprintln!("[winshotx] grabación guardada en {}", resultado.path);
            }
            Err(error) => eprintln!("[winshotx] no se ha podido guardar la grabación: {error}"),
        }
    }
    let _ = app.emit(EVENT_SESSION_READY, session.id);
}

/// Las sesiones cuya lista de fotogramas salió hacia el editor SIN miniaturas, y cuándo.
///
/// Es para una carrera del editor (S29b): al abrirse pide la lista junto con los ajustes y si
/// hay ffmpeg, y la guarda cuando han llegado las cuatro cosas. Si la tira termina justo en
/// ese rato, el aviso le hace pedir la lista otra vez, esa respuesta (con miniaturas) llega
/// ANTES que la primera, y la primera (sin ellas) la pisa: la tira se queda latiendo para
/// siempre. En la 0.4.8 pasaba cuando la tira acababa en esos ~200 ms; desde que la tira no
/// hace una miniatura por fotograma, acaba casi siempre ahí. El arreglo de verdad es de la
/// página (apuntado para S28); mientras, el aviso se repite en cuanto la página ha guardado
/// la lista vieja, que es cuando pide `session_studio` (lo pide justo después, con la sesión
/// ya puesta), y como red, `REPETIR_AVISO_TRAS` después de la respuesta vieja.
static SIN_MINIATURAS: parking_lot::Mutex<Vec<(String, Instant)>> = parking_lot::Mutex::new(Vec::new());

/// La red: lo que se espera desde una lista sin miniaturas hasta repetir el aviso aunque la
/// página no haya pedido `session_studio`.
const REPETIR_AVISO_TRAS: Duration = Duration::from_millis(1500);

/// Lo llama `session_frames` cuando contesta con fotogramas que aún no tienen miniatura.
pub(crate) fn lista_sin_miniaturas(id: &str) {
    let mut lista = SIN_MINIATURAS.lock();
    lista.retain(|(otro, cuando)| otro != id && cuando.elapsed() < Duration::from_secs(60));
    lista.push((id.to_string(), Instant::now()));
}

/// Saca la marca de esa sesión, si la había, con la hora de la lista vieja.
fn quitar_lista_vieja(id: &str) -> Option<Instant> {
    let mut lista = SIN_MINIATURAS.lock();
    let cuando = lista.iter().find(|(otro, _)| otro == id).map(|(_, c)| *c);
    lista.retain(|(otro, _)| otro != id);
    cuando
}

/// Cuánto falta para la red: nada si la última lista que salió ya las llevaba.
fn repetir_aviso_en(salio_sin: Option<Instant>, ahora: Instant) -> Option<Duration> {
    let salio_sin = salio_sin?;
    Some((salio_sin + REPETIR_AVISO_TRAS).saturating_duration_since(ahora))
}

/// Avisa al editor de que la tira está en disco y, si a ese editor ya le salió la lista sin
/// miniaturas, deja puesta la red (ver `SIN_MINIATURAS`).
pub(crate) fn avisar_de_la_tira(app: &AppHandle, id: &str) {
    let _ = app.emit(EVENT_SESSION_THUMBS, id.to_string());
    let salio_sin = SIN_MINIATURAS.lock().iter().find(|(otro, _)| otro == id).map(|(_, c)| *c);
    if let Some(espera) = repetir_aviso_en(salio_sin, Instant::now()) {
        let app = app.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(espera);
            if quitar_lista_vieja(&id).is_some() {
                crate::crono::marca("tira-aviso-de-red");
                let _ = app.emit(EVENT_SESSION_THUMBS, id);
            }
        });
    }
}

/// Lo llama `session_studio`: la página ya ha guardado la lista que pidió al abrirse. Si esa
/// lista salió sin miniaturas y la tira ya está, se le repite el aviso ahora, que ya no la
/// pisa nada.
pub(crate) fn la_pagina_tiene_su_lista(app: &AppHandle, session: &SessionData) {
    let tira_hecha = !session.frames.is_empty() && session.frames.iter().all(|f| !f.thumb_path.is_empty());
    if tira_hecha && quitar_lista_vieja(&session.id).is_some() {
        crate::crono::marca("tira-aviso-repetido");
        let _ = app.emit(EVENT_SESSION_THUMBS, session.id.clone());
    }
}

/// Abre una sesión ya guardada (y ya en `state.sessions`) en el editor, y le prepara lo que
/// espera a tenerlo delante: las miniaturas de la tira y la vista previa si falta. Lo usan
/// `entregar` y la orden `open` del canal de agentes (S15). Con `al_lado`, el editor que
/// hubiera abierto se queda (`windows_mgr::open_editor_al_lado`).
pub(crate) fn al_editor(app: &AppHandle, session: &SessionData, al_lado: bool) -> Result<()> {
    let state = app.state::<AppState>();
    // Aunque el editor no se abra, lo de abajo se hace igual, como antes de sacarlo aquí: el
    // error se devuelve al final.
    let abierto = if al_lado {
        windows_mgr::open_editor_al_lado(app, &session.id)
    } else {
        windows_mgr::open_editor(app, &session.id)
    };
    // Y ahora las miniaturas, con el editor ya abierto. Antes se hacian ANTES de abrirlo
    // y con un minuto de grabacion la barra decia «Guardando…» varios segundos sin que
    // hubiera nada que guardar: solo miniaturas que el editor puede esperar.
    let mut con_miniaturas = session.clone();
    match record::generate_thumbnails(&mut con_miniaturas) {
        Ok(()) => {
            crate::crono::marca("miniaturas-hechas");
            let _ = con_miniaturas.persist();
            state
                .sessions
                .write()
                .insert(con_miniaturas.id.clone(), con_miniaturas);
            avisar_de_la_tira(app, &session.id);
        }
        Err(error) => eprintln!("[winshotx] sin miniaturas para la tira: {error}"),
    }
    // Y si la vista previa en vivo no llego a escribirse, se escribe ahora por detras,
    // por el mismo camino que el rescate del anillo. El editor ya esta abierto y
    // escucha ese aviso, asi que el play se enciende solo cuando esta.
    //
    // Antes esto no existia y la sesion llegaba sin MP4 y sin nadie que avisara: el
    // cartel de «preparando la reproduccion» se quedaba para siempre, sin porcentaje,
    // con el play apagado y sin decir que no iba a venir.
    if session.mp4_path.is_none() {
        crate::replay::preparar_por_detras(app, session.id.clone());
    }
    abierto
}

// S15 (agente)
/// Para la grabación y NO vuelve hasta que la sesión está guardada, sin abrir el editor ni
/// exportar nada: es la orden `stop` del canal de agentes, que contesta con la sesión ya
/// lista para `export`. La barra pasa por «Guardando…» y se cierra, igual que con `stop`.
///
/// Espera a propósito, al revés que `stop`: no la llama nunca el hilo de un atajo, sino el
/// de una conexión del canal, que puede esperar lo que haga falta.
///
/// Con `solo`, para únicamente si lo que se graba es esa sesión: es lo que usa el tope de
/// `maxSeconds`, que no debe parar la grabación de otro que haya empezado entretanto.
pub fn parar_sin_editor(app: &AppHandle, solo: Option<&str>) -> Result<SessionData> {
    let state = app.state::<AppState>();
    let recording = {
        let mut guard = state.recording.lock();
        if solo.is_some_and(|id| guard.as_ref().is_some_and(|r| r.id != id)) {
            return Err(AppError::NoRecording);
        }
        guard.take()
    };
    let Some(recording) = recording else {
        return Err(AppError::NoRecording);
    };
    avisar_barra(app, tick_de(&recording, true));
    crate::tray_menu::fuera_de_la_grabacion(app, false);
    crate::miniatura::fuera_de_la_grabacion(false);
    #[cfg(target_os = "linux")]
    crate::tray::al_cambiar_la_grabacion(app);
    let barra = recording.barra.clone();
    let resultado = terminar(recording);
    cerrar_esta_barra(app, barra.as_deref());
    let session = resultado?;
    if session.frames.is_empty() {
        let _ = std::fs::remove_dir_all(&session.dir);
        return Err(AppError::Msg(
            "no se ha capturado ningún fotograma; prueba a bajar los fps".into(),
        ));
    }
    state
        .sessions
        .write()
        .insert(session.id.clone(), session.clone());
    let _ = app.emit(EVENT_SESSION_READY, session.id.clone());
    Ok(session)
}

/// Como se exporta una grabacion cuando nadie la va a recortar: entera, al tamanno al
/// que se grabo, con el sonido que tenga, y a la carpeta de los ajustes. Son los mismos
/// valores con los que el editor abre su panel, para que «sin editor» de el mismo archivo
/// que «editor y Ctrl+S sin tocar nada».
pub(crate) fn peticion_por_defecto(session: &SessionData) -> crate::exporter::ExportRequest {
    crate::exporter::ExportRequest {
        session_id: session.id.clone(),
        format: if session.format == "gif" { "gif" } else { "mp4" }.into(),
        engine: "native".into(),
        limite_mb: None,
        from: 0,
        to: session.frames.len().saturating_sub(1),
        desde_ms: None,
        hasta_ms: None,
        width: session.width,
        height: session.height,
        fps: session.fps.min(30),
        quality: 80,
        audio: session.has_audio,
        loop_forever: true,
        margin: 0,
        background: String::new(),
        shadow: false,
        annotations: Vec::new(),
        crop: None,
        file: None,
        zoom: 0.0,
        clicks: false,
        keys: false,
        // El puntero se dibuja, al tamanno normal: sin esto el video saldria sin raton,
        // porque la grabacion ya no lo mete en los fotogramas.
        cursor: if session.cursor_capturado {
            0.0
        } else {
            crate::encode::estudio::puntero_normal(session.height)
        },
        speed: 1.0,
        smooth_cursor: false,
        hide_idle_cursor: false,
        corners: 0,
        volume: 1.0,
        zoom_speed: 1.0,
        // Lo que se guarda sin pasar por el editor lleva la webcam si se grabó, donde la pone
        // el editor sin tocar nada: en una esquina, en círculo y pequeña. Sin esto la cámara
        // encendida al grabar no salía en el archivo.
        edicion: crate::contrato::Edicion {
            camara: session
                .camara
                .is_some()
                .then(|| crate::encode::camara_estudio::de_fabrica(session.width, session.height)),
            ..Default::default()
        },
        destination: None,
        copy_to_clipboard: false,
    }
}

/// Cierra la barra de grabacion desde un hilo neutral, nunca desde el del atajo.
fn cerrar_barra(app: &AppHandle, barra: Option<String>) {
    let handle = app.clone();
    std::thread::spawn(move || cerrar_esta_barra(&handle, barra.as_deref()));
}

/// Tira la grabacion. Vuelve enseguida, como `stop`, y la carpeta se borra por detras.
pub fn cancel(app: &AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    let Some(recording) = state.recording.lock().take() else {
        cerrar_barra(app, None);
        return Err(AppError::NoRecording);
    };
    recording.descartar.store(true, Ordering::Relaxed);
    crate::tray_menu::fuera_de_la_grabacion(app, false);
    crate::miniatura::fuera_de_la_grabacion(false);
    #[cfg(target_os = "linux")]
    crate::tray::al_cambiar_la_grabacion(app);
    cerrar_barra(app, recording.barra.clone());
    std::thread::spawn(move || match terminar(recording) {
        Ok(session) => {
            let _ = std::fs::remove_dir_all(&session.dir);
        }
        Err(error) => eprintln!("fallo al descartar: {error}"),
    });
    Ok(())
}

pub fn set_paused(app: &AppHandle, paused: bool) -> Result<()> {
    let state = app.state::<AppState>();
    let guard = state.recording.lock();
    let recording = guard.as_ref().ok_or(AppError::NoRecording)?;
    let mut pause_started = recording.pause_started.lock();
    if paused {
        if pause_started.is_none() {
            *pause_started = Some(Instant::now());
        }
    } else if let Some(started) = pause_started.take() {
        recording
            .paused_ms
            .fetch_add(started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
    recording.pause.store(paused, Ordering::Relaxed);
    #[cfg(any(windows, target_os = "linux"))]
    if let Some(marco) = recording.marco.as_ref() {
        marco.pausado(paused);
    }
    Ok(())
}

/// Convierte una captura estatica en una sesion de un solo fotograma,
/// para que el editor pueda escalarla y exportarla como cualquier otra.
pub fn session_from_image(app: &AppHandle, image: &RgbaImage, region: Rect) -> Result<SessionData> {
    let state = app.state::<AppState>();
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let dir = state.session_dir(&id);
    std::fs::create_dir_all(&dir)?;

    let mut cache = FrameCache::new(&dir)?;
    cache.push_rgba(image.as_raw(), image.width(), image.height(), 0)?;
    let frames = cache.finish(0, 1)?;

    let mut session = SessionData {
        id: id.clone(),
        dir,
        region,
        fps: 1,
        format: "still".into(),
        has_audio: false,
        audio: None,
        // Una captura fija no tiene clics que anotar: no hay tiempo dentro.
        clics: Vec::new(),
        cursor_capturado: false,
        formas: Vec::new(),
        punteros: Vec::new(),
        cambios_puntero: Vec::new(),
        marcas_zoom: Vec::new(),
        camara: None,
        escritura: Vec::new(),
        pistas: None,
        teclas: Vec::new(),
        cursor: Vec::new(),
        width: image.width(),
        height: image.height(),
        mp4_path: None,
        frames,
    };
    record::generate_thumbnails(&mut session)?;
    session.persist()?;
    state.sessions.write().insert(id, session.clone());
    Ok(session)
}

/// Issue #34: la grabacion lee de la tarjeta solo lo que cambia.
#[cfg(all(test, windows))]
mod fogon {
    use super::*;
    use crate::record::delta::{recortar, Parche};
    use crate::record::win::{CapturedFrame, Reciclados};

    /// Una pantalla en BGRA en la que en cada paso se mueve un cuadro y parpadea otro.
    fn pantalla(ancho: u32, alto: u32, paso: u32) -> Vec<u8> {
        let mut p = vec![0u8; (ancho * alto) as usize * 4];
        for (i, pixel) in p.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % ancho, i as u32 / ancho);
            let cuadro = (paso * 5..paso * 5 + 12).contains(&x) && (20..32).contains(&y);
            let parpadeo = x >= ancho - 6 && y < 6 && paso % 2 == 0;
            let color = if cuadro { [10, 200, 30] } else if parpadeo { [250, 5, 90] } else { [(x * 3) as u8, (y * 5) as u8, 77] };
            pixel[..3].copy_from_slice(&color);
            pixel[3] = 255;
        }
        p
    }

    fn sesion(dir: &std::path::Path, ancho: u32, alto: u32) -> SessionData {
        serde_json::from_value(serde_json::json!({
            "id": "fogon", "dir": dir, "region": {"x": 0, "y": 0, "width": ancho, "height": alto},
            "fps": 60, "format": "mp4", "hasAudio": false, "width": ancho, "height": alto,
            "mp4Path": null, "frames": []
        }))
        .unwrap()
    }

    fn al_disco(nombre: &str, por_zonas: bool) -> (Vec<Vec<u8>>, Vec<u8>) {
        let (ancho, alto) = (160u32, 90u32);
        let dir = std::env::temp_dir().join(format!("winshotx-fogon-{nombre}-{}", std::process::id()));
        let mut session = sesion(&dir, ancho, alto);
        let mut cache = FrameCache::new(&dir).unwrap();
        let mut fogon = Fogon::nuevo(ancho, alto);
        let mut sin_previa = None;
        for paso in 0..20u32 {
            let entera = pantalla(ancho, alto, paso);
            // Lo que manda la captura: el primero entero, y despues solo lo que cambio, con
            // zonas mas holgadas de la cuenta, como las da la tarjeta (de 16 en 16).
            let (bgra, zonas) = if por_zonas && paso > 0 {
                let zonas = vec![
                    Parche { x: (paso * 5).saturating_sub(8), y: 16, width: 32, height: 20 },
                    Parche { x: ancho - 16, y: 0, width: 16, height: 16 },
                ];
                (zonas.iter().flat_map(|z| recortar(&entera, ancho, *z).to_vec()).collect(), Some(zonas))
            } else {
                (entera, None)
            };
            // Sin codificador la vista previa no se prepara: aqui se hace a mano lo mismo.
            match &zonas {
                Some(z) => pegar_zonas_al_reves(&bgra, z, ancho, alto, &mut fogon.dado_la_vuelta),
                None => flip_rows_en(&bgra, ancho, alto, &mut fogon.dado_la_vuelta),
            }
            let frame = CapturedFrame { bgra, ts_ms: u64::from(paso) * 17, zonas, video: None };
            assert!(fogon.fotograma(frame, &mut cache, &mut sin_previa, None, &Reciclados::default()).unwrap());
        }
        session.frames = cache.finish(400, 60).unwrap();
        let imagenes = (0..session.frames.len())
            .map(|i| crate::record::read_frame(&session, i).unwrap().into_raw())
            .collect();
        let previa = fogon.dado_la_vuelta.clone();
        let _ = std::fs::remove_dir_all(&dir);
        (imagenes, previa)
    }

    #[test]
    fn por_zonas_se_guarda_la_misma_imagen_que_entera() {
        let (zonas, previa_zonas) = al_disco("zonas", true);
        let (enteras, previa_enteras) = al_disco("enteras", false);
        assert_eq!(zonas.len(), 20);
        assert!(zonas == enteras, "lo guardado por zonas no es lo mismo que lo guardado entero");
        assert!(previa_zonas == previa_enteras, "la vista previa por zonas no es la misma");
        // Y es la pantalla de verdad: el ultimo paso, con los colores en su sitio.
        let mut ultima = pantalla(160, 90, 19);
        bgra_a_rgba_en_sitio(&mut ultima);
        assert!(zonas[19] == ultima, "el ultimo fotograma no es la pantalla");
    }

    fn cpu_del_proceso() -> f64 {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap() };
        let s = |t: &FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e7;
        s(&t[2]) + s(&t[3])
    }

    /// Lo que cuesta grabar a 60 una ventana de mentira de 1080p que no se ve (ver
    /// `banco_ventana`), leyendo entero (la 0.6.7) y por zonas. No graba la pantalla de nadie.
    ///
    /// `cargo test --release --lib medir_la_grabacion -- --ignored --nocapture`
    #[test]
    #[ignore = "graba 40 s una ventana de mentira que no se ve"]
    fn medir_la_grabacion() {
        use crate::record::banco_ventana::{Escena, Pantalla, ALTO, ANCHO};
        use crate::record::{cola, win};

        for escena in [Escena::Raton, Escena::Video] {
            for solo_cambios in [false, true] {
                let ventana = Pantalla::abrir(escena);
                let dir = std::env::temp_dir().join(format!("winshotx-medir-grabacion-{}", std::process::id()));
                let mut session = sesion(&dir, ANCHO, ALTO);
                session.mp4_path = Some(dir.join("preview.mp4"));
                let mut cache = FrameCache::new(&dir).unwrap();
                let mut encoder = build_preview_encoder(&session, None);
                assert!(encoder.is_some(), "sin vista previa no se mide lo mismo que graba la app");
                let mut fogon = Fogon::nuevo(ANCHO, ALTO);
                let (sender, receiver) = cola::con_tope::<win::CapturedFrame>(cola::TOPE);
                let medidas = Arc::new(win::Medidas::default());
                let stop = Arc::new(AtomicBool::new(false));
                let reciclados = win::Reciclados::default();
                let control = win::start_window(
                    ventana.hwnd,
                    false,
                    60,
                    win::CaptureFlags {
                        sender,
                        crop: (0, 0, 0, 0),
                        stop: stop.clone(),
                        pause: Arc::default(),
                        paused_ms: Arc::default(),
                        fps: 0,
                        medidas: medidas.clone(),
                        start: Instant::now(),
                        reciclados: reciclados.clone(),
                        solo_cambios,
                        video: None,
                    },
                )
                .unwrap();
                // Un segundo para que arranque todo, y ocho medidos.
                let mut tiempos: Vec<u64> = Vec::new();
                let (mut cpu, mut pintor, mut desde) = (0.0, Duration::ZERO, Instant::now());
                let mut midiendo = false;
                while !midiendo || desde.elapsed() < Duration::from_secs(8) {
                    if !midiendo && desde.elapsed() > Duration::from_secs(1) {
                        midiendo = true;
                        (cpu, pintor, desde) = (cpu_del_proceso(), ventana.cpu_pintor(), Instant::now());
                    }
                    let Ok(frame) = receiver.recv_timeout(Duration::from_millis(50)) else { continue };
                    if midiendo {
                        tiempos.push(frame.ts_ms);
                    }
                    fogon.fotograma(frame, &mut cache, &mut encoder, None, &reciclados).unwrap();
                }
                let real = desde.elapsed().as_secs_f64();
                let gastado = cpu_del_proceso() - cpu - (ventana.cpu_pintor() - pintor).as_secs_f64();
                stop.store(true, Ordering::Relaxed);
                drop(receiver);
                let _ = control.stop();
                let _ = encoder.map(|e| e.finish());
                drop(ventana);
                let _ = std::fs::remove_dir_all(&dir);
                let huecos: Vec<u64> = tiempos.windows(2).map(|p| p[1] - p[0]).collect();
                println!(
                    "{escena:?} {}: {:.1} fps, {} huecos de mas de 25 ms (el peor, {}), {:.0} % de un nucleo; {}",
                    if solo_cambios { "por zonas" } else { "entera   " },
                    tiempos.len() as f64 / real,
                    huecos.iter().filter(|h| **h > 25).count(),
                    huecos.iter().max().unwrap_or(&0),
                    gastado / real * 100.0,
                    medidas.resumen(),
                );
            }
        }
    }
}

#[cfg(all(test, windows))]
mod pruebas_de_audio {
    /// Fabrica un MP4 pequenno con imagen y sonido usando el mismo camino que la
    /// grabacion de verdad, y comprueba que el archivo sale con pista de sonido dentro.
    ///
    /// No corre sola porque usa el codificador por hardware de Windows:
    /// `cargo test --lib el_mp4_sale_con_pista -- --ignored --nocapture`.
    ///
    /// Comprueba lo unico que no se puede saber leyendo el codigo: que Media Foundation
    /// acepta ese formato de audio. Si lo rechaza, el MP4 sale mudo y no se entera nadie
    /// hasta que alguien reproduce el video.
    #[test]
    #[ignore]
    fn el_mp4_sale_con_pista_de_sonido() {
        use windows_capture::encoder::{
            AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
            VideoSettingsSubType,
        };

        let (ancho, alto, fps) = (320u32, 240u32, 30u32);
        let unico = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let destino = std::env::temp_dir().join(format!("winshotx-audio-{unico}.mp4"));

        let mut encoder = VideoEncoder::new(
            VideoSettingsBuilder::new(ancho, alto)
                .sub_type(VideoSettingsSubType::H264)
                .frame_rate(fps)
                .bitrate(2_000_000),
            AudioSettingsBuilder::default()
                .channel_count(2)
                .sample_rate(48_000)
                .bit_per_sample(16)
                .disabled(false),
            ContainerSettingsBuilder::default(),
            &destino,
        )
        .expect("no se ha podido crear el codificador");

        // Un segundo: treinta fotogramas y el sonido que les corresponde.
        let bgra = vec![90u8; (ancho * alto) as usize * 4];
        // 48.000 instantes por segundo entre 30 fotogramas, dos canales de dos bytes.
        let por_fotograma = vec![0u8; (48_000 / 30) * 2 * 2];
        for i in 0..fps {
            encoder
                .send_frame_buffer(&bgra, i as i64 * (10_000_000 / fps as i64))
                .expect("no se ha podido enviar el fotograma");
            encoder
                .send_audio_buffer(&por_fotograma, 0)
                .expect("no se ha podido enviar el sonido");
        }
        encoder.finish().expect("no se ha podido cerrar el MP4");

        let bytes = std::fs::read(&destino).expect("no se ha escrito el MP4");
        let _ = std::fs::remove_file(&destino);
        println!("MP4 de un segundo con sonido: {} bytes", bytes.len());

        // `mp4a` es como se llama la pista de audio dentro del archivo. Si no está, el
        // vídeo salió mudo por mucho que el codificador no se quejara.
        let tiene_pista = bytes.windows(4).any(|v| v == b"mp4a");
        assert!(tiene_pista, "el MP4 ha salido sin pista de sonido");
        assert!(bytes.len() > 5_000, "el MP4 ha salido demasiado pequeño");
    }
}

/// S11 (pistas): lo que sale de la grabación, con trozos de mentira y sin ningún aparato.
#[cfg(all(test, windows))]
mod pruebas_de_pistas {
    use super::SalidaDeAudio;
    use crate::record::audio::{Captura, Formato, Fuentes, Trozo};
    use crate::record::pistas::{leer_wav, ARCHIVO_MICROFONO, ARCHIVO_PC};

    const FORMATO: Formato = Formato { canales: 2, muestras_por_segundo: 48_000, bits_por_muestra: 32 };

    fn flotantes(v: &[f32]) -> Vec<u8> {
        crate::record::mezcla::como_bytes(v)
    }

    fn enteros(b: &[u8]) -> Vec<i16> {
        b.chunks_exact(2).map(|m| i16::from_le_bytes([m[0], m[1]])).collect()
    }

    fn carpeta(nombre: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("winshotx-pistas-{nombre}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Con el PC y el micrófono, cada uno acaba en su WAV con SOLO lo suyo, del mismo largo
    /// y en el mismo orden en que llegó. Hasta la 0.4.0 todo iba sumado a `audio.pcm` y la
    /// voz ya no se podía separar de la música.
    #[test]
    fn el_pc_y_la_voz_van_cada_uno_a_su_archivo() {
        let dir = carpeta("dos");
        let (tx, captura) = Captura::de_mentira(FORMATO, Fuentes { sistema: true, microfono: true });
        let mut salida = SalidaDeAudio::abrir(Some(captura), &dir);
        tx.send(Trozo { datos: flotantes(&[0.5, 0.5]), voz: Some(flotantes(&[0.25, -0.25])), desde_el_inicio: 0 })
            .unwrap();
        salida.volcar(&mut None);
        // Un trozo en que el micrófono no llegó: su voz es silencio, del mismo largo.
        tx.send(Trozo { datos: flotantes(&[-0.5, 1.0]), voz: Some(flotantes(&[0.0, 0.0])), desde_el_inicio: 0 })
            .unwrap();
        let (audio, pistas) = salida.cerrar(&mut None);

        let audio = audio.expect("la grabación tiene sonido");
        assert_eq!((audio.channels, audio.sample_rate), (2, 48_000));
        let pistas = pistas.expect("la sesión dice qué pistas trae");
        assert_eq!(pistas.sistema.as_deref(), Some(ARCHIVO_PC));
        assert_eq!(pistas.microfono.as_deref(), Some(ARCHIVO_MICROFONO));
        // Y lo más alto de cada una, que es con lo que el editor avisa de una pista muda.
        assert_eq!(pistas.pico_sistema, Some(i16::MAX as u16));
        assert_eq!(pistas.pico_microfono, Some((i16::MAX / 4) as u16));

        let (_, pc) = leer_wav(&dir.join(ARCHIVO_PC)).expect("el WAV del PC");
        let (_, voz) = leer_wav(&dir.join(ARCHIVO_MICROFONO)).expect("el WAV de la voz");
        let max = i16::MAX;
        assert_eq!(enteros(&pc), vec![max / 2, max / 2, -max / 2, max], "el PC, sin la voz encima");
        assert_eq!(enteros(&voz), vec![max / 4, -max / 4, 0, 0], "la voz, sin el PC");
        assert!(!dir.join("audio.pcm").exists(), "ya no se escribe la mezcla en crudo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Al pulsar «parar» se deja de oír ya, pero lo que ya se oyó se guarda entero: el
    /// escritor puede ir atrasado, y su cola no puede alargar las pistas (12-nov-2026).
    #[test]
    fn al_parar_se_deja_de_oir_sin_perder_lo_oido() {
        let dir = carpeta("parar");
        let (tx, captura) = Captura::de_mentira(FORMATO, Fuentes { sistema: true, microfono: false });
        let salida = SalidaDeAudio::abrir(Some(captura), &dir);
        tx.send(Trozo { datos: flotantes(&[0.5, 0.5]), voz: None, desde_el_inicio: 0 }).unwrap();
        assert!(!salida.captura.as_ref().unwrap().avisada());
        salida.dejar_de_oir();
        assert!(salida.captura.as_ref().unwrap().avisada(), "la captura tiene que saber que pare");
        let _ = salida.cerrar(&mut None);
        let (_, pc) = leer_wav(&dir.join(ARCHIVO_PC)).expect("el WAV del PC");
        assert_eq!(enteros(&pc).len(), 2, "lo oído antes de parar sigue en la pista");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Solo el micrófono: el maestro ES la voz, y va a su archivo; no hay pista del PC.
    #[test]
    fn solo_con_microfono_hay_una_pista_de_voz() {
        let dir = carpeta("voz");
        let (tx, captura) = Captura::de_mentira(FORMATO, Fuentes { sistema: false, microfono: true });
        let salida = SalidaDeAudio::abrir(Some(captura), &dir);
        tx.send(Trozo { datos: flotantes(&[0.5, 0.5]), voz: None, desde_el_inicio: 0 }).unwrap();
        let (_, pistas) = salida.cerrar(&mut None);
        let pistas = pistas.unwrap();
        assert_eq!(pistas.sistema, None);
        assert_eq!(pistas.microfono.as_deref(), Some(ARCHIVO_MICROFONO));
        assert!(!dir.join(ARCHIVO_PC).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Se pidió micrófono y no se llegó a abrir: los trozos llegan sin voz, y la sesión no
    /// dice que tiene una voz que no grabó (ni deja su archivo). Y una grabación sin un solo
    /// byte de sonido dice que no tiene, para que nadie busque un archivo vacío.
    #[test]
    fn lo_que_no_se_abrio_ni_sono_no_es_una_pista() {
        let dir = carpeta("sin");
        let (tx, captura) = Captura::de_mentira(FORMATO, Fuentes { sistema: true, microfono: true });
        let salida = SalidaDeAudio::abrir(Some(captura), &dir);
        tx.send(Trozo { datos: flotantes(&[0.1, 0.1]), voz: None, desde_el_inicio: 0 }).unwrap();
        let (_, pistas) = salida.cerrar(&mut None);
        assert_eq!(pistas.unwrap().microfono, None);
        assert!(!dir.join(ARCHIVO_MICROFONO).exists(), "ni un WAV vacío de la voz");

        let (_tx, captura) = Captura::de_mentira(FORMATO, Fuentes { sistema: true, microfono: true });
        let (audio, pistas) = SalidaDeAudio::abrir(Some(captura), &dir).cerrar(&mut None);
        assert!(audio.is_none() && pistas.is_none(), "sin sonido no hay pistas");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// S12 (cámara antes): cuánto se espera al empezar.
#[cfg(test)]
mod pruebas_del_arranque {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Lo que espera `sonar_al_empezar` cuando se graba sonido: la marimba y su margen.
    const MARIMBA: Duration = Duration::from_millis(750);

    /// Munito, 12 de noviembre de 2026: «los primeros 3 segundos mi vídeo de la cámara está
    /// congelado». La cámara se enciende antes y se la espera, pero a la vez que la marimba:
    /// con su Insta360 (unos 2 s), el arranque se retrasa 2 s, no 2,75.
    #[test]
    fn la_camara_y_la_marimba_se_esperan_a_la_vez() {
        assert_eq!(retraso_al_empezar(MARIMBA, Some(ms(2_093))), ms(2_093));
        assert_eq!(retraso_al_empezar(MARIMBA, Some(ms(300))), MARIMBA, "una cámara rápida no retrasa nada");
        assert_eq!(
            retraso_al_empezar(Duration::ZERO, Some(ms(1_977))),
            ms(1_977),
            "sin sonido que grabar no hay marimba que esperar: solo la cámara"
        );
    }

    #[test]
    fn sin_camara_el_arranque_es_el_de_antes() {
        assert_eq!(retraso_al_empezar(MARIMBA, None), MARIMBA);
        assert_eq!(retraso_al_empezar(Duration::ZERO, None), Duration::ZERO);
    }

    #[test]
    fn a_la_camara_se_la_espera_como_mucho_tres_segundos() {
        assert_eq!(retraso_al_empezar(MARIMBA, Some(Duration::MAX)), TOPE_DE_LA_CAMARA);
        assert_eq!(retraso_al_empezar(Duration::ZERO, Some(ms(10_000))), ms(3_000));
        assert_eq!(TOPE_DE_LA_CAMARA, ms(3_000));
    }

    /// Lo que hace `start` de verdad: la marimba no vuelve hasta que acaba, y después se espera
    /// a la cámara `falta_por_la_camara`, o menos si da su imagen antes. Eso, con cualquier
    /// marimba y cualquier cámara, tiene que dar `retraso_al_empezar`: si las esperas se
    /// sumaran, una cámara que no llega haría esperar 3,75 s y la de Munito, 2,75.
    #[test]
    fn la_espera_de_start_es_la_de_la_cuenta() {
        let camaras = [0, 300, 750, 1_977, 2_093, 2_999, 3_000, 10_000].map(ms);
        for marimba in [Duration::ZERO, ms(60), MARIMBA, ms(3_500)] {
            for camara in camaras.into_iter().chain([Duration::MAX]) {
                let llega_despues = camara.saturating_sub(marimba);
                let esperado = marimba + falta_por_la_camara(marimba).min(llega_despues);
                assert_eq!(
                    esperado,
                    retraso_al_empezar(marimba, Some(camara)),
                    "marimba {marimba:?}, cámara {camara:?}"
                );
            }
        }
        assert_eq!(falta_por_la_camara(MARIMBA), ms(2_250));
        assert_eq!(falta_por_la_camara(Duration::ZERO), TOPE_DE_LA_CAMARA);
        assert_eq!(falta_por_la_camara(ms(3_200)), Duration::ZERO);
    }

    /// Mientras una grabación espera a la cámara todavía no está en `state.recording`: otra
    /// no puede arrancar en ese rato.
    #[test]
    fn mientras_una_arranca_no_puede_arrancar_otra() {
        let primera = Arrancando::tomar().expect("no había ninguna arrancando");
        assert!(Arrancando::tomar().is_none(), "una segunda ha arrancado encima de la primera");
        drop(primera);
        assert!(Arrancando::tomar().is_some(), "acabada la primera, ya se puede");
    }
}

#[cfg(test)]
mod pruebas_del_destino {
    use super::*;

    /// Con el editor apagado, un video en un equipo que no puede escribir MP4 (un AppImage, un
    /// Ubuntu sin el codificador) no se puede guardar solo: va al editor, que lo dice. Antes
    /// se quedaba en la carpeta temporal, sin archivo y sin aviso.
    #[test]
    fn sin_editor_un_video_que_no_se_puede_guardar_en_mp4_va_al_editor() {
        assert_eq!(destino(false, "mp4", || false), Destino::Editor);
    }

    /// Lo de siempre no cambia: con el editor apagado se guarda sola si hay MP4, y un GIF
    /// siempre, que no pasa por ningun codificador del sistema.
    #[test]
    fn sin_editor_se_guarda_sola_lo_que_se_puede_guardar() {
        assert_eq!(destino(false, "mp4", || true), Destino::Carpeta);
        assert_eq!(destino(false, "gif", || false), Destino::Carpeta);
    }

    /// Con el editor encendido va al editor, y ni se mira que codificadores hay (mirarlo
    /// escribe un MP4 de prueba).
    #[test]
    fn con_editor_va_al_editor_sin_mirar_los_codificadores() {
        assert_eq!(destino(true, "mp4", || unreachable!("no hace falta mirarlo")), Destino::Editor);
        assert_eq!(destino(true, "gif", || unreachable!("no hace falta mirarlo")), Destino::Editor);
    }

    /// Un GIF con el editor apagado tampoco los mira.
    #[test]
    fn un_gif_no_mira_los_codificadores() {
        assert_eq!(destino(false, "gif", || unreachable!("no hace falta mirarlo")), Destino::Carpeta);
    }
}

#[cfg(test)]
mod pruebas_del_aviso_de_la_tira {
    use super::*;

    /// Si la lista salió con miniaturas (o no salió), el aviso va una vez y ya.
    #[test]
    fn sin_lista_vieja_no_se_repite() {
        assert_eq!(repetir_aviso_en(None, Instant::now()), None);
    }

    /// Si salió sin ellas hace nada, se repite cuando la respuesta vieja ya ha llegado seguro.
    #[test]
    fn con_una_lista_vieja_reciente_se_repite_despues() {
        let ahora = Instant::now();
        let espera = repetir_aviso_en(Some(ahora), ahora).expect("se repite");
        assert_eq!(espera, REPETIR_AVISO_TRAS);
        let espera = repetir_aviso_en(Some(ahora), ahora + Duration::from_millis(400)).unwrap();
        assert_eq!(espera, REPETIR_AVISO_TRAS - Duration::from_millis(400));
    }

    /// Y si salió hace mucho, se repite ya, sin esperar.
    #[test]
    fn con_una_lista_vieja_antigua_se_repite_ya() {
        let antes = Instant::now();
        let espera = repetir_aviso_en(Some(antes), antes + Duration::from_secs(5)).unwrap();
        assert_eq!(espera, Duration::ZERO);
    }

    /// La marca se saca una sola vez: el aviso repetido y la red no avisan los dos.
    #[test]
    fn la_lista_vieja_se_recoge_una_vez() {
        lista_sin_miniaturas("s29b-c");
        assert!(quitar_lista_vieja("s29b-c").is_some());
        assert!(quitar_lista_vieja("s29b-c").is_none());
    }

    /// Lo que apunta `session_frames` lo recoge el aviso de ESA sesión, y solo una vez.
    #[test]
    fn la_lista_sin_miniaturas_se_apunta_por_sesion() {
        lista_sin_miniaturas("s29b-a");
        lista_sin_miniaturas("s29b-b");
        let de = |id: &str| SIN_MINIATURAS.lock().iter().filter(|(o, _)| o == id).count();
        assert_eq!(de("s29b-a"), 1);
        lista_sin_miniaturas("s29b-a");
        assert_eq!(de("s29b-a"), 1, "la misma sesión se apunta una vez, con la hora de la última");
        SIN_MINIATURAS.lock().retain(|(o, _)| o != "s29b-a" && o != "s29b-b");
    }
}

#[cfg(test)]
mod pruebas_de_la_region {
    use super::*;

    /// Una region que cruza de una pantalla a otra se graba solo en la que se lleva mas de
    /// ella, y una que cabe en una se queda igual (las pantallas de Munito, 16-nov).
    #[test]
    fn un_video_se_queda_en_la_pantalla_donde_cae_mas() {
        let pantallas = [
            Rect { x: 0, y: 0, width: 1920, height: 1080 },
            Rect { x: -1920, y: 483, width: 1920, height: 1080 },
            Rect { x: 0, y: 1080, width: 1920, height: 1200 },
        ];
        let dentro = Rect { x: 100, y: 100, width: 800, height: 600 };
        assert_eq!(dentro_de_su_monitor(dentro, &pantallas), dentro);
        assert_eq!(
            dentro_de_su_monitor(Rect { x: -300, y: 600, width: 800, height: 300 }, &pantallas),
            Rect { x: 0, y: 600, width: 500, height: 300 },
            "cruzando a la izquierda, se queda la principal, donde cae mas"
        );
        assert_eq!(
            dentro_de_su_monitor(Rect { x: 100, y: 1000, width: 400, height: 400 }, &pantallas),
            Rect { x: 100, y: 1080, width: 400, height: 320 },
            "cruzando al portatil, se queda el portatil"
        );
        let en_ninguna = Rect { x: -20_000, y: 0, width: 10, height: 10 };
        assert_eq!(dentro_de_su_monitor(en_ninguna, &pantallas), en_ninguna);
        assert_eq!(dentro_de_su_monitor(dentro, &[]), dentro);
    }
}
