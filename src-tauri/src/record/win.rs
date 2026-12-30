use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor as WcMonitor;
use windows_capture::settings::{
    CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use crate::capture::{hdr, Rect};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use crate::error::{AppError, Result};
use crate::record::cola::Entrega;
use crate::record::comparar_gpu::{Cambio, Comparador};
use crate::record::delta::Parche;
use crate::record::ritmo::{Horas, Ritmo};

/// El cursor y el borde amarillo, como se pueden pedir en ESTE Windows.
///
/// Sin el borde y con el cursor como diga el usuario, donde se deja. Windows 10 no deja
/// quitar el borde (`IsBorderRequired` llega con la 10.0.20348) y la 1903 y la 1909 no dejan
/// elegir el cursor (`IsCursorCaptureEnabled`, la 2004): pedirlo hacía que windows-capture se
/// negara a empezar (`BorderConfigUnsupported`), y la grabación no arrancaba en ningún
/// Windows 10 de casa. Ahí se graba con lo de Windows: el borde se ve en la pantalla, no en el
/// vídeo, y el cursor sale siempre.
fn como_se_puede(
    capture_cursor: bool,
    cursor_se_elige: bool,
    borde_se_quita: bool,
) -> (CursorCaptureSettings, DrawBorderSettings) {
    let cursor = match (cursor_se_elige, capture_cursor) {
        (false, _) => CursorCaptureSettings::Default,
        (true, true) => CursorCaptureSettings::WithCursor,
        (true, false) => CursorCaptureSettings::WithoutCursor,
    };
    let borde = if borde_se_quita { DrawBorderSettings::WithoutBorder } else { DrawBorderSettings::Default };
    (cursor, borde)
}

/// `como_se_puede` con lo que dice este Windows.
fn cursor_y_borde(capture_cursor: bool) -> (CursorCaptureSettings, DrawBorderSettings) {
    use windows_capture::graphics_capture_api::GraphicsCaptureApi as Api;
    como_se_puede(
        capture_cursor,
        Api::is_cursor_settings_supported().unwrap_or(false),
        Api::is_border_settings_supported().unwrap_or(false),
    )
}

/// Cada cuanto deja Windows que llegue un fotograma, con lo que dice este Windows.
fn cada_cuanto(fps: u32) -> MinimumUpdateIntervalSettings {
    use windows_capture::graphics_capture_api::GraphicsCaptureApi as Api;
    intervalo(fps, Api::is_minimum_update_interval_supported().unwrap_or(false))
}

/// Issue #34. Desde Windows 11 24H2, si no se le dice nada, Windows no entrega mas de uno cada
/// 16,7 ms: en una pantalla de 144 Hz son 48 por segundo, elija lo que elija `Ritmo` despues.
/// Se le pide un cuarto del paso, para poder quedarse con el que cae mas cerca de su turno, y
/// nunca menos de 1 ms: por debajo hace como si no se le hubiera dicho nada
/// (robmikh/Win32CaptureSample#82).
fn intervalo(fps: u32, se_puede: bool) -> MinimumUpdateIntervalSettings {
    if !se_puede {
        return MinimumUpdateIntervalSettings::Default;
    }
    MinimumUpdateIntervalSettings::Custom(Duration::from_millis((250 / u64::from(fps.max(1))).max(1)))
}

/// windows-capture identifica monitores por HMONITOR, asi que se lo pedimos a Win32.
pub(crate) fn monitor_at(x: i32, y: i32) -> Result<WcMonitor> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};

    let handle = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if handle.is_invalid() {
        return Err(AppError::Msg("no hay monitor en esa posición".into()));
    }
    Ok(WcMonitor::from_raw_hmonitor(handle.0))
}

/// Un fotograma recien capturado, ya recortado a la region y en BGRA.
pub struct CapturedFrame {
    /// El fotograma entero, o, si viene `zonas`, solo esas zonas una detras de otra.
    pub bgra: Vec<u8>,
    pub ts_ms: u64,
    /// S29: con `CaptureFlags::solo_cambios`, lo que cambio desde el fotograma anterior
    /// que se ENTREGO (no desde el anterior que dibujo Windows): sus rectangulos, en
    /// coordenadas de la region, y en `bgra` los pixeles de cada uno, fila a fila y uno
    /// detras de otro. `None` es un fotograma entero, como siempre.
    ///
    /// Quien lo pide tiene que aplicar TODOS los que le lleguen, en orden, sobre su copia:
    /// tirar uno es quedarse con un trozo de pantalla viejo para siempre (hasta el siguiente
    /// entero).
    pub zonas: Option<Vec<Parche>>,
    /// Issue #28: con `CaptureFlags::video`, el fotograma entero no viene en `bgra` (que va
    /// vacio) sino aqui, en una textura de la tarjeta camino del codificador de video.
    pub video: Option<super::anillo_video::FotogramaDeVideo>,
}

impl super::cola::Peso for CapturedFrame {
    fn peso(&self) -> u64 {
        self.bgra.len() as u64
    }
}

/// Como va la captura, para el registro y para los bancos. En microsegundos.
#[derive(Default)]
pub struct Medidas {
    pub entregados: AtomicU64,
    /// Lo que tardan en llegar desde que salen en pantalla: la suma y el peor.
    pub retraso: AtomicU64,
    pub retraso_peor: AtomicU64,
    /// Lo que la captura ha estado esperando sitio en la cola.
    pub espera: AtomicU64,
}

impl Medidas {
    /// Una linea para el registro: si alguien dice que su video va a tirones, aqui se ve si
    /// los fotogramas llegaban tarde o si el escritor no daba abasto.
    pub fn resumen(&self) -> String {
        let entregados = self.entregados.load(Ordering::Relaxed);
        let ms = |us: u64| us as f64 / 1000.0;
        format!(
            "{entregados} fotogramas capturados; llegan {:.1} ms despues de verse (el peor, {:.1}); la captura ha esperado {:.0} ms al disco",
            ms(self.retraso.load(Ordering::Relaxed)) / entregados.max(1) as f64,
            ms(self.retraso_peor.load(Ordering::Relaxed)),
            ms(self.espera.load(Ordering::Relaxed)),
        )
    }
}

#[derive(Clone)]
pub struct CaptureFlags {
    pub sender: Entrega<CapturedFrame>,
    /// Recorte dentro del monitor: x1, y1, x2, y2.
    pub crop: (u32, u32, u32, u32),
    pub stop: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    /// Milisegundos acumulados en pausa, para que el reloj no cuente ese tiempo.
    pub paused_ms: Arc<AtomicU64>,
    /// Los fotogramas por segundo pedidos. Los ponen `start` y `start_window`.
    pub fps: u32,
    pub medidas: Arc<Medidas>,
    /// El cero del reloj de los fotogramas. Lo crea quien arranca la grabacion y lo
    /// comparte con el hilo que muestrea el raton: asi el rastro y la imagen van en el
    /// mismo tiempo. Antes cada uno tenia su `Instant::now()` y se separaban unos
    /// milisegundos que no se podian corregir.
    pub start: Instant,
    /// Los bufers ya usados que vuelven para el siguiente fotograma. Ver `Reciclados`.
    pub reciclados: Reciclados,
    /// S29: entregar solo lo que cambio (ver `CapturedFrame::zonas`) cuando Windows sabe
    /// decirlo. Lo pide el anillo, que corre toda la tarde y casi siempre ve una pantalla
    /// en la que solo se mueve el raton. La grabacion normal no: su codificador quiere el
    /// fotograma entero en cada vuelta.
    pub solo_cambios: bool,
    /// Issue #28: el anillo en video. Puesto (y mientras su interruptor no diga lo contrario),
    /// lo que cambia no se lee a la CPU: se copia de textura a textura en la tarjeta y va al
    /// codificador de video (`CapturedFrame::video`). Solo lo pide el anillo de Windows.
    pub video: Option<super::anillo_video::SinVideo>,
}

/// Bufers de fotograma que van y vuelven, para no reservar ocho megabytes nuevos sesenta
/// veces por segundo.
///
/// **Medido el 17 de septiembre de 2026** (`bench_anillo`, en release): copiar un fotograma
/// de 1920x1080 a un `Vec` recien reservado cuesta 3,4 ms, y copiarlo a uno que ya se uso
/// cuesta 0,5 ms. La diferencia no es la copia, es que Windows tiene que buscar y poner a
/// cero ocho megabytes de paginas nuevas cada vez, y el anillo hace eso toda la tarde.
///
/// Quien consume el fotograma lo devuelve con `devolver` cuando termina; la captura coge
/// uno con `coger` antes de copiar. Si no hay ninguno devuelto se reserva uno nuevo, como
/// antes: esto es un ahorro, nunca una espera.
#[derive(Clone, Default)]
pub struct Reciclados(Arc<parking_lot::Mutex<Vec<Vec<u8>>>>);

impl Reciclados {
    /// Cuantos se guardan como mucho. Los que sobren se sueltan: si el consumidor va por
    /// detras y devuelve de golpe, no hace falta quedarse con veinte fotogramas en memoria.
    const TOPE: usize = 4;

    /// Un bufer vacio, con la memoria de la vez anterior si la hay.
    pub fn coger(&self) -> Vec<u8> {
        self.0.lock().pop().unwrap_or_default()
    }

    /// Devuelve un bufer para que lo use el siguiente fotograma.
    pub fn devolver(&self, mut bufer: Vec<u8>) {
        bufer.clear();
        let mut guardados = self.0.lock();
        if guardados.len() < Self::TOPE {
            guardados.push(bufer);
        }
    }
}

/// La textura de la que se leen los fotogramas, guardada entre uno y otro.
///
/// **Medido en S29:** el crate creaba una textura de ocho megabytes NUEVA en cada fotograma
/// (`Frame::buffer_crop`) y copiaba a ella la pantalla entera. Guardandola, ademas, se queda
/// con lo que tenia: copiar a ella solo las zonas que cambiaron basta para que siga teniendo
/// la pantalla entera al dia (es lo que comprueba `verificacion`).
struct Lector {
    textura: windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    ancho: u32,
    alto: u32,
}

impl Lector {
    fn nuevo(frame: &Frame, ancho: u32, alto: u32) -> std::result::Result<Self, windows::core::Error> {
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_CPU_ACCESS_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ancho,
            Height: alto,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut textura = None;
        unsafe { frame.device().CreateTexture2D(&desc, None, Some(&mut textura))? };
        Ok(Self {
            textura: textura.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?,
            ancho,
            alto,
        })
    }
}

pub struct RegionCapture {
    blanco: Option<f32>,
    conversor: Option<hdr::Conversor>,
    flags: CaptureFlags,
    ritmo: Ritmo,
    horas: Horas,
    lector: Option<Lector>,
    /// Con `solo_cambios`: la comparacion en la GPU con el ultimo fotograma entregado. Ver
    /// `comparar_gpu`.
    comparador: Option<Comparador>,
    /// Si crear el comparador fallo una vez, no se reintenta en cada fotograma: se sigue
    /// leyendo entero, como siempre.
    sin_comparador: bool,
    /// Con `CaptureFlags::video`: la tarjeta de esta captura, ya prestada al codificador, y
    /// las texturas en las que se le dejan los fotogramas. Se crean con el primero.
    video: Option<(Arc<super::anillo_video::Tarjeta>, super::anillo_video::Piscina)>,
    /// Si el ultimo fotograma fue a la tarjeta: al volver a la CPU, el primero va entero.
    en_video: bool,
    /// Cuantos se han saltado por no quedar texturas libres (el codificador va por detras).
    saltados: u64,
}

impl GraphicsCaptureApiHandler for RegionCapture {
    type Flags = (CaptureFlags, Option<f32>);
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> std::result::Result<Self, Self::Error> {
        // Este hilo es el que recibe la pantalla: `new` corre ya en el.
        crate::platform::hilo_puntual();
        Ok(Self {
            ritmo: Ritmo::nuevo(ctx.flags.0.fps),
            horas: Horas::default(),
            flags: ctx.flags.0,
            blanco: ctx.flags.1,
            conversor: None,
            lector: None,
            comparador: None,
            sin_comparador: false,
            video: None,
            en_video: false,
            saltados: 0,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> std::result::Result<(), Self::Error> {
        if self.flags.stop.load(Ordering::Relaxed) {
            control.stop();
            return Ok(());
        }
        // En pausa no se lee nada. Al volver, el comparador sigue teniendo el ultimo que se
        // entrego, asi que lo que cambio mientras tanto sale en la primera comparacion.
        if self.flags.pause.load(Ordering::Relaxed) {
            return Ok(());
        }

        // Windows entrega fotogramas al ritmo del compositor; aqui se recorta al fps pedido.
        // Los que se saltan no hacen falta para nada: se compara siempre con el ultimo
        // ENTREGADO, no con el anterior de Windows.
        let now = Instant::now();
        let retraso = retraso_de(frame);
        let visto = now.checked_sub(retraso).unwrap_or(now).saturating_duration_since(self.flags.start);
        let visto_us = visto.as_micros() as u64;
        if !self.ritmo.toca(visto_us) {
            return Ok(());
        }

        let (x1, y1, x2, y2) = self.flags.crop;
        // Grabando una VENTANA, su tamanno puede cambiar mientras se graba, y el
        // codificador necesita el mismo tamanno en todos los fotogramas. Se coge lo que
        // haya y lo que falte se queda en negro; si la ventana se ha ido del todo, este
        // fotograma se salta.
        let (ancho_real, alto_real) = (frame.width(), frame.height());
        let (hasta_x, hasta_y) = (x2.min(ancho_real), y2.min(alto_real));
        if x1 >= hasta_x || y1 >= hasta_y {
            return Ok(());
        }
        let pedido = ((x2 - x1) as usize, (y2 - y1) as usize);
        let hay = (hasta_x - x1, hasta_y - y1);
        let entera = hay == (pedido.0 as u32, pedido.1 as u32);

        // La conversion ya recorta. Desde aqui las dos vias reciben el mismo BGRA.
        let (textura, (x1, y1)) = if let Some(blanco) = self.blanco {
            if self.conversor.as_ref().is_none_or(|c| c.medida != hay) {
                self.conversor = Some(hdr::Conversor::nuevo(frame.device(), hay, (x1, y1), blanco)?);
            }
            let c = self.conversor.as_ref().expect("se acaba de crear");
            (c.convertir(frame.device(), frame.device_context(), frame.as_raw_texture())?, (0, 0))
        } else {
            (frame.as_raw_texture().clone(), (x1, y1))
        };

        // Issue #28: a la tarjeta (el anillo en video) o a la CPU (todo lo demas, y el anillo
        // si el video no vale). El codificador no puede cambiar de medida a mitad: si la
        // pantalla cambia de resolucion, el anillo sigue en QOI.
        let quiere_video = self.flags.video.as_ref().is_some_and(|sin| !sin.puesto());
        if quiere_video && !entera {
            eprintln!("[captura] la pantalla ha cambiado de medida: el anillo sigue sin video");
            self.dejar_el_video();
        }
        let a_la_tarjeta = quiere_video && entera;
        if self.en_video && !a_la_tarjeta {
            // El anillo de QOI empieza vacio: lo primero que le llegue tiene que ir entero.
            self.en_video = false;
            self.video = None;
            if let Some(comparador) = self.comparador.as_mut() {
                comparador.olvidar();
            }
        }
        if !a_la_tarjeta && self.lector.as_ref().is_none_or(|l| (l.ancho, l.alto) != hay) {
            self.lector = Some(Lector::nuevo(frame, hay.0, hay.1)?);
        }

        // Que se lee: solo lo que cambio, o todo. El comparador solo cuando se pidio y la
        // region esta entera (una ventana que encogio va entera, rellena de negro).
        if self.flags.solo_cambios && entera && !self.sin_comparador {
            if self.comparador.as_ref().is_none_or(|c| c.medida() != hay) {
                match Comparador::nuevo(frame.device(), DXGI_FORMAT_B8G8R8A8_UNORM, hay.0, hay.1) {
                    Ok(c) => self.comparador = Some(c),
                    Err(error) => {
                        eprintln!("[captura] sin comparar en la GPU, se lee entero: {error}");
                        self.sin_comparador = true;
                        self.comparador = None;
                    }
                }
            }
        } else {
            self.comparador = None;
        }
        let zonas = match self.comparador.as_mut() {
            Some(comparador) => match comparador.comparar(frame.device_context(), &textura, (x1, y1)) {
                // El mismo fotograma: ni se lee ni se manda, y el ritmo no lo cuenta.
                Ok(Cambio::Nada) => return Ok(()),
                Ok(Cambio::Entero) => None,
                Ok(Cambio::Zonas(zonas)) => Some(zonas),
                Err(error) => {
                    eprintln!("[captura] la comparacion en la GPU ha fallado, se lee entero: {error}");
                    self.sin_comparador = true;
                    self.comparador = None;
                    None
                }
            },
            None => None,
        };
        let ts_ms = self.horas.marcar(visto_us / 1000, self.flags.paused_ms.load(Ordering::Relaxed));
        let medidas = Arc::clone(&self.flags.medidas);
        medidas.entregados.fetch_add(1, Ordering::Relaxed);
        medidas.retraso.fetch_add(retraso.as_micros() as u64, Ordering::Relaxed);
        medidas.retraso_peor.fetch_max(retraso.as_micros() as u64, Ordering::Relaxed);

        if a_la_tarjeta {
            match self.a_la_tarjeta(frame, &textura, (x1, y1), hay) {
                Ok(Some(video)) => {
                    self.ritmo.entregado(visto_us);
                    self.en_video = true;
                    self.flags.sender.send(CapturedFrame { bgra: Vec::new(), ts_ms, zonas: None, video: Some(video) });
                }
                Ok(None) => {
                    // El codificador va por detras y no queda textura libre. Este se salta, y
                    // el siguiente va entero aunque no cambie nada: si no, lo que cambio aqui
                    // se quedaria fuera hasta que algo volviera a moverse.
                    self.saltados += 1;
                    if self.saltados % 300 == 1 {
                        eprintln!("[captura] {} fotogramas saltados: el codificador de video no da abasto", self.saltados);
                    }
                    if let Some(comparador) = self.comparador.as_mut() {
                        comparador.olvidar();
                    }
                }
                Err(error) => {
                    eprintln!("[captura] el video de la tarjeta ha fallado, el anillo sigue sin video: {error}");
                    self.dejar_el_video();
                    if let Some(comparador) = self.comparador.as_mut() {
                        comparador.olvidar();
                    }
                }
            }
            return Ok(());
        }
        self.ritmo.entregado(visto_us);

        // De donde se lee: de la copia que ya hizo el comparador (la region recortada, en
        // 0,0), o del fotograma de Windows.
        let lector = self.lector.as_ref().expect("el lector se acaba de crear");
        let (origen, esquina) = match self.comparador.as_ref().and_then(Comparador::ultimo) {
            Some(textura) => (textura, (0, 0)),
            None => (&textura, (x1, y1)),
        };
        let data = leer(frame.device_context(), origen, esquina, lector, &zonas, pedido, &self.flags.reciclados)?;
        #[cfg(test)]
        if zonas.is_some() && verificacion::ACTIVA.load(Ordering::Relaxed) {
            verificacion::comparar(frame, &textura, lector, (x1, y1));
        }

        let esperando = Instant::now();
        self.flags.sender.send(CapturedFrame {
            bgra: data,
            ts_ms,
            zonas,
            video: None,
        });
        medidas.espera.fetch_add(esperando.elapsed().as_micros() as u64, Ordering::Relaxed);
        Ok(())
    }

    fn on_closed(&mut self) -> std::result::Result<(), Self::Error> {
        self.flags.stop.store(true, Ordering::Relaxed);
        Ok(())
    }
}

impl RegionCapture {
    /// Copia la region del fotograma a una textura libre del codificador, sin salir de la
    /// tarjeta, y la deja lista para mandar. `None` si no queda ninguna libre.
    ///
    /// La region sale de la copia que ya hizo el comparador (recortada, en 0,0, de la misma
    /// medida y formato que las del codificador), o del fotograma de Windows si no lo hay.
    /// **Despues, `Flush`**: el codificador lee la textura desde sus hilos, y sin el lee lo de
    /// antes de la copia y graba negro (`anillo_video::Trozo::escribir`).
    fn a_la_tarjeta(
        &mut self,
        frame: &Frame,
        textura: &ID3D11Texture2D,
        (x1, y1): (u32, u32),
        (ancho, alto): (u32, u32),
    ) -> crate::error::Result<Option<super::anillo_video::FotogramaDeVideo>> {
        use super::anillo_video::{FotogramaDeVideo, Piscina, Tarjeta};
        use windows::Win32::Graphics::Direct3D11::D3D11_BOX;

        if self.video.as_ref().is_none_or(|(_, piscina)| (piscina.ancho, piscina.alto) != (ancho, alto)) {
            // La tarjeta de la captura, tal cual: el codificador la acepta sin el soporte de video
            // con el que la crea el banco (`la_textura_de_la_captura_llega_al_codificador_...`).
            let tarjeta = Arc::new(Tarjeta::de(frame.device())?);
            let piscina = Piscina::nueva(&tarjeta, ancho, alto)?;
            self.video = Some((tarjeta, piscina));
        }
        let (tarjeta, piscina) = self.video.as_ref().expect("se acaba de crear");
        // El procesador de video las suelta enseguida: se espera un poco antes de saltar este.
        let mut libre = None;
        for _ in 0..10 {
            libre = piscina.coger()?;
            if libre.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let Some((muestra, destino)) = libre else {
            return Ok(None);
        };
        let contexto = frame.device_context();
        unsafe {
            match self.comparador.as_ref().and_then(Comparador::ultimo) {
                Some(region) => contexto.CopyResource(&destino, region),
                None => {
                    let caja = D3D11_BOX { left: x1, top: y1, front: 0, right: x1 + ancho, bottom: y1 + alto, back: 1 };
                    contexto.CopySubresourceRegion(&destino, 0, 0, 0, 0, textura, 0, Some(&caja));
                }
            }
            contexto.Flush();
        }
        Ok(Some(FotogramaDeVideo { muestra, tarjeta: tarjeta.clone() }))
    }

    /// Deja el video para el resto de la captura: el anillo vuelve a QOI.
    fn dejar_el_video(&mut self) {
        if let Some(sin_video) = &self.flags.video {
            sin_video.poner();
        }
        self.video = None;
    }
}

/// S29: la prueba de que leer solo las zonas no pierde nada. Puesta, cada fotograma que se
/// lee por zonas se lee TAMBIEN entero (por el camino de siempre del crate) y se compara
/// pixel a pixel con lo que tiene la textura guardada: si se escapara un cambio, ahi
/// saldria. Asi se vio que las zonas que dice Windows NO valen (ver `comparar_gpu`). Solo
/// en pruebas.
#[cfg(test)]
pub(crate) mod verificacion {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use windows_capture::frame::Frame;

    pub static ACTIVA: AtomicBool = AtomicBool::new(false);
    pub static MIRADOS: AtomicU64 = AtomicU64::new(0);
    pub static MALOS: AtomicU64 = AtomicU64::new(0);
    pub static PIXELES_MALOS: AtomicU64 = AtomicU64::new(0);

    pub fn reiniciar() {
        MIRADOS.store(0, Ordering::Relaxed);
        MALOS.store(0, Ordering::Relaxed);
        PIXELES_MALOS.store(0, Ordering::Relaxed);
    }

    pub(super) fn comparar(frame: &mut Frame, textura: &super::ID3D11Texture2D, lector: &super::Lector, (x1, y1): (u32, u32)) {
        use windows::Win32::Graphics::Direct3D11::{D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ};
        let fresco = if frame.desc().Format != super::DXGI_FORMAT_B8G8R8A8_UNORM {
            // En HDR la referencia es la textura ya convertida, no los ocho bytes de scRGB.
            let entero = super::Lector::nuevo(frame, lector.ancho, lector.alto).unwrap();
            super::leer(frame.device_context(), textura, (0, 0), &entero, &None,
                (lector.ancho as usize, lector.alto as usize), &super::Reciclados::default()).unwrap()
        } else {
            let Ok(buffer) = frame.buffer_crop(x1, y1, x1 + lector.ancho, y1 + lector.alto) else {
                return;
            };
            let mut apoyo = Vec::new();
            buffer.as_nopadding_buffer(&mut apoyo).to_vec()
        };
        let contexto = frame.device_context();
        let mut mapa = D3D11_MAPPED_SUBRESOURCE::default();
        if unsafe { contexto.Map(&lector.textura, 0, D3D11_MAP_READ, 0, Some(&mut mapa)) }.is_err() {
            return;
        }
        let fila = lector.ancho as usize * 4;
        let mut malos = 0u64;
        for y in 0..lector.alto as usize {
            let guardada =
                unsafe { std::slice::from_raw_parts((mapa.pData as *const u8).add(y * mapa.RowPitch as usize), fila) };
            let nueva = &fresco[y * fila..(y + 1) * fila];
            if guardada != nueva {
                malos += guardada
                    .chunks_exact(4)
                    .zip(nueva.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count() as u64;
            }
        }
        unsafe { contexto.Unmap(&lector.textura, 0) };
        MIRADOS.fetch_add(1, Ordering::Relaxed);
        if malos > 0 {
            MALOS.fetch_add(1, Ordering::Relaxed);
            PIXELES_MALOS.fetch_add(malos, Ordering::Relaxed);
        }
    }
}

/// Copia de la GPU a la textura guardada lo que haya que leer (esas zonas, o la region
/// entera) y lo saca a un bufer: las zonas una detras de otra, o el fotograma entero con lo
/// que falte en negro si la ventana encogio.
/// Lo que ha tardado este fotograma en llegar aqui desde que salio en pantalla.
///
/// Windows lo dice en el reloj del sistema (cientos de nanosegundos), el mismo contador en el
/// que se apoya `Instant`. Un valor raro (del futuro, o de hace mas de un cuarto de segundo,
/// como el primero de una pantalla que llevaba rato quieta) cuenta como recien llegado: es lo
/// que se hacia con todos hasta la 0.6.7.
fn retraso_de(frame: &Frame) -> Duration {
    // A mano y no por la caja `windows`: pedirle una pieza mas recompila medio proyecto.
    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceCounter(cuenta: *mut i64) -> i32;
        fn QueryPerformanceFrequency(por_segundo: *mut i64) -> i32;
    }

    let (mut cuenta, mut por_segundo) = (0i64, 0i64);
    let leido = unsafe { QueryPerformanceCounter(&mut cuenta) != 0 && QueryPerformanceFrequency(&mut por_segundo) != 0 };
    let Ok(salio) = frame.timestamp() else { return Duration::ZERO };
    if !leido || por_segundo <= 0 {
        return Duration::ZERO;
    }
    let ahora = (i128::from(cuenta) * 10_000_000 / i128::from(por_segundo)) as i64;
    match u64::try_from(ahora - salio.Duration) {
        Ok(cientos) if cientos < 2_500_000 => Duration::from_nanos(cientos * 100),
        _ => Duration::ZERO,
    }
}

fn leer(
    contexto: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    origen: &windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    (x1, y1): (u32, u32),
    lector: &Lector,
    zonas: &Option<Vec<Parche>>,
    pedido: (usize, usize),
    reciclados: &Reciclados,
) -> std::result::Result<Vec<u8>, windows::core::Error> {
    use windows::Win32::Graphics::Direct3D11::{D3D11_BOX, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ};

    let entera = [Parche { x: 0, y: 0, width: lector.ancho, height: lector.alto }];
    let que = zonas.as_deref().unwrap_or(&entera);
    for z in que {
        let caja = D3D11_BOX {
            left: x1 + z.x,
            top: y1 + z.y,
            front: 0,
            right: x1 + z.x + z.width,
            bottom: y1 + z.y + z.height,
            back: 1,
        };
        unsafe {
            contexto.CopySubresourceRegion(&lector.textura, 0, z.x, z.y, 0, origen, 0, Some(&caja));
        }
    }
    let mut mapa = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { contexto.Map(&lector.textura, 0, D3D11_MAP_READ, 0, Some(&mut mapa))? };
    let paso = mapa.RowPitch as usize;
    let base = mapa.pData as *const u8;
    let fila = |y: u32, x: u32, ancho: u32| -> &[u8] {
        // SAFETY: la textura mide `lector.ancho` x `lector.alto` y esta mapeada hasta el
        // Unmap de abajo; las zonas caen dentro (salen de teselas recortadas a la region).
        unsafe { std::slice::from_raw_parts(base.add(y as usize * paso + x as usize * 4), ancho as usize * 4) }
    };
    let mut data = reciclados.coger();
    match zonas {
        Some(zonas) => {
            data.reserve(zonas.iter().map(|z| z.pixeles() as usize * 4).sum());
            for z in zonas {
                for y in z.y..z.y + z.height {
                    data.extend_from_slice(fila(y, z.x, z.width));
                }
            }
        }
        None if (lector.ancho as usize, lector.alto as usize) == pedido => {
            data.reserve(pedido.0 * pedido.1 * 4);
            for y in 0..lector.alto {
                data.extend_from_slice(fila(y, 0, lector.ancho));
            }
        }
        None => {
            data.resize(pedido.0 * pedido.1 * 4, 0);
            for y in 0..lector.alto as usize {
                let destino = y * pedido.0 * 4;
                data[destino..destino + lector.ancho as usize * 4].copy_from_slice(fila(y as u32, 0, lector.ancho));
            }
        }
    }
    unsafe { contexto.Unmap(&lector.textura, 0) };
    Ok(data)
}

pub type Control =
    windows_capture::capture::CaptureControl<RegionCapture, Box<dyn std::error::Error + Send + Sync>>;

/// Arranca la captura de la region sobre el monitor que la contiene.
/// `monitor_origin` viene de la enumeracion de xcap, que si expone coordenadas.
pub fn start(
    region: Rect,
    monitor_origin: (i32, i32),
    capture_cursor: bool,
    fps: u32,
    flags_base: CaptureFlags,
) -> Result<Control> {
    let (cx, cy) = region.center();
    let monitor = monitor_at(cx, cy)?;
    let blanco = hdr::blanco_hdr(&monitor);

    let x1 = (region.x - monitor_origin.0).max(0) as u32;
    let y1 = (region.y - monitor_origin.1).max(0) as u32;
    let flags = CaptureFlags {
        crop: (x1, y1, x1 + region.width, y1 + region.height),
        fps: fps.max(1),
        ..flags_base
    };

    let (cursor, borde) = cursor_y_borde(capture_cursor);
    let settings = Settings::new(
        monitor,
        cursor,
        borde,
        SecondaryWindowSettings::Default,
        cada_cuanto(fps),
        DirtyRegionSettings::Default,
        hdr::formato(blanco),
        (flags, blanco),
    );

    RegionCapture::start_free_threaded(settings).map_err(|e| AppError::Msg(e.to_string()))
}

/// Arranca la captura de UNA VENTANA, se vea o no se vea.
///
/// Es lo que no se puede hacer capturando la pantalla y recortando: ahi lo que se graba es
/// lo que hay delante, asi que cualquier cosa que pase por encima (un aviso, el explorador,
/// otra ventana) acaba dentro del video. Windows compone cada ventana por su cuenta, y
/// pidiendole ESA, lo de delante no sale.
///
/// **El tamanno se clava al que tiene al empezar.** Una ventana se puede redimensionar
/// mientras se graba y el codificador necesita que todos los fotogramas midan igual: si
/// crece, se graba el trozo de siempre; si encoge, lo que falta se queda en negro.
pub fn start_window(
    hwnd: isize,
    capture_cursor: bool,
    fps: u32,
    flags_base: CaptureFlags,
) -> Result<Control> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};

    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
    let ventana = HWND(hwnd as *mut core::ffi::c_void);
    let monitor = unsafe { MonitorFromWindow(ventana, MONITOR_DEFAULTTONEAREST) };
    let blanco = hdr::blanco_hdr(&WcMonitor::from_raw_hmonitor(monitor.0));
    // El tamanno que se le pide a Windows es el del marco REAL (el que compone el
    // escritorio), no el de `GetWindowRect`, que incluye el borde invisible de las sombras
    // y dejaria franjas transparentes a los lados.
    let mut marco = RECT::default();
    let medida = unsafe {
        DwmGetWindowAttribute(
            ventana,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut marco).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if medida.is_err() {
        return Err(AppError::Msg("esa ventana ya no está".into()));
    }
    let ancho = (marco.right - marco.left).max(1) as u32;
    let alto = (marco.bottom - marco.top).max(1) as u32;

    let flags = CaptureFlags {
        // Entera: el recorte dentro de la ventana lo hace despues el editor, que ahi si se
        // puede deshacer.
        crop: (0, 0, ancho, alto),
        fps: fps.max(1),
        ..flags_base
    };

    let (cursor, borde) = cursor_y_borde(capture_cursor);
    let settings = Settings::new(
        windows_capture::window::Window::from_raw_hwnd(ventana.0),
        cursor,
        borde,
        SecondaryWindowSettings::Default,
        cada_cuanto(fps),
        DirtyRegionSettings::Default,
        hdr::formato(blanco),
        (flags, blanco),
    );

    RegionCapture::start_free_threaded(settings).map_err(|e| AppError::Msg(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #34: sin esto Windows entrega 48 por segundo en una pantalla de 144 Hz.
    #[test]
    fn a_windows_se_le_piden_fotogramas_de_sobra_para_elegir() {
        use MinimumUpdateIntervalSettings as I;
        assert_eq!(intervalo(60, true), I::Custom(Duration::from_millis(4)));
        assert_eq!(intervalo(30, true), I::Custom(Duration::from_millis(8)));
        // Con menos de 1 ms Windows vuelve a su tope de siempre.
        assert_eq!(intervalo(1_000, true), I::Custom(Duration::from_millis(1)));
        // Antes de la 24H2 no existe, y pedirlo es no arrancar.
        assert_eq!(intervalo(60, false), I::Default);
    }

    /// Lo que se pide en cada Windows: en el 11 como siempre, y en el 10 lo de Windows, que
    /// es lo único con lo que la grabación arranca (revisión del 16-nov).
    #[test]
    fn en_windows_10_se_graba_con_lo_que_deja() {
        use CursorCaptureSettings as C;
        use DrawBorderSettings as B;
        let ok = |(c, b): (C, B), (ec, eb): (C, B)| c == ec && b == eb;
        assert!(ok(como_se_puede(true, true, true), (C::WithCursor, B::WithoutBorder)), "Windows 11");
        assert!(ok(como_se_puede(false, true, true), (C::WithoutCursor, B::WithoutBorder)));
        assert!(ok(como_se_puede(false, true, false), (C::WithoutCursor, B::Default)), "Windows 10 2004 a 22H2");
        assert!(ok(como_se_puede(false, false, false), (C::Default, B::Default)), "Windows 10 1903 y 1909");
        // Y en este Windows 11 se sigue quitando el borde, como antes.
        assert!(cursor_y_borde(true).1 == B::WithoutBorder);
    }

    use std::sync::mpsc::channel;
    use std::time::Duration;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, ShowWindow,
        SW_SHOWNOACTIVATE, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const CLASE: &[u16] = &[
        b'w' as u16, b's' as u16, b'x' as u16, b'-' as u16, b'p' as u16, b'r' as u16,
        b'u' as u16, b'e' as u16, b'b' as u16, b'a' as u16, 0,
    ];

    /// Lo unico que hace esta ventana es dejarse pintar del color de su clase.
    unsafe extern "system" fn procedimiento(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    /// Un rectangulo magenta, encima de todo y que no se puede pulsar, en la esquina de la
    /// pantalla principal. El magenta no sale en ningun escritorio por accidente.
    fn ventana_magenta(region: Rect) -> isize {
        let instancia = unsafe { GetModuleHandleW(None) }.expect("sin instancia");
        let clase = WNDCLASSW {
            hInstance: instancia.into(),
            lpszClassName: PCWSTR(CLASE.as_ptr()),
            lpfnWndProc: Some(procedimiento),
            hbrBackground: unsafe { CreateSolidBrush(COLORREF(0x00FF_00FF)) },
            ..Default::default()
        };
        let _ = unsafe { RegisterClassW(&clase) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                PCWSTR(CLASE.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                region.x,
                region.y,
                region.width as i32,
                region.height as i32,
                None,
                None,
                Some(instancia.into()),
                None,
            )
        }
        .expect("no se ha podido abrir la ventana de prueba");
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        hwnd.0 as isize
    }

    /// Graba la region medio segundo y dice si el ultimo fotograma lleva magenta.
    fn sale_el_magenta(region: Rect, ventana: isize) -> bool {
        // Windows solo entrega un fotograma cuando algo cambia en el monitor. Con la
        // pantalla quieta llegaba UNO y luego nada, y esta prueba dependia de que el
        // terminal estuviera escribiendo en esa pantalla para pasar. Asi que la propia
        // ventana se mueve un pixel de un lado a otro mientras dura la captura, y los
        // fotogramas llegan porque hay motivo, no por suerte.
        //
        // La mueve ESTE hilo, que es el que la creo: desde otro hilo `SetWindowPos` manda
        // el mensaje al dueño, que estaria aqui esperando fotogramas sin atenderlo, y se
        // queda colgado para siempre. Ya paso.
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        };
        let hwnd = HWND(ventana as *mut core::ffi::c_void);
        let mut paso = 0;
        let (sender, receiver) = channel::<CapturedFrame>();
        let stop = Arc::new(AtomicBool::new(false));
        let control = start(
            region,
            (0, 0),
            false,
            30,
            CaptureFlags {
                sender: sender.into(),
                crop: (0, 0, 0, 0),
                stop: stop.clone(),
                pause: Arc::new(AtomicBool::new(false)),
                paused_ms: Arc::new(AtomicU64::new(0)),
                fps: 0,
                medidas: Default::default(),
                start: Instant::now(),
                reciclados: Reciclados::default(),
                solo_cambios: false,
                video: None,
            },
        )
        .expect("no se ha podido arrancar la captura");

        // El ULTIMO de medio segundo, no el primero: los primeros fotogramas pueden venir
        // de antes de que el compositor haya pintado el cambio.
        let hasta = Instant::now() + Duration::from_millis(600);
        let mut ultimo = None;
        while Instant::now() < hasta {
            paso = (paso + 1) % 2;
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    region.x + paso,
                    region.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            if let Ok(frame) = receiver.recv_timeout(Duration::from_millis(30)) {
                ultimo = Some(frame);
            }
        }
        stop.store(true, Ordering::Relaxed);
        let _ = control.stop();

        let frame = ultimo.expect("la captura no ha dado ni un fotograma");
        // BGRA: magenta es azul al maximo, verde a cero y rojo al maximo.
        frame
            .bgra
            .chunks_exact(4)
            .any(|p| p[0] > 200 && p[1] < 60 && p[2] > 200)
    }

    /// Graba LA VENTANA medio segundo y dice si lo que sale es suyo.
    ///
    /// Igual que `sale_el_magenta`, pero pidiendole a Windows esa ventana en vez de un
    /// trozo de pantalla. Se mueve desde este hilo por lo mismo: es el que la creo.
    fn graba_la_ventana(ventana: isize, region: Rect) -> Option<CapturedFrame> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        };
        let hwnd = HWND(ventana as *mut core::ffi::c_void);
        let mut paso = 0;
        let (sender, receiver) = channel::<CapturedFrame>();
        let stop = Arc::new(AtomicBool::new(false));
        let control = start_window(
            ventana,
            false,
            30,
            CaptureFlags {
                sender: sender.into(),
                crop: (0, 0, 0, 0),
                stop: stop.clone(),
                pause: Arc::new(AtomicBool::new(false)),
                paused_ms: Arc::new(AtomicU64::new(0)),
                fps: 0,
                medidas: Default::default(),
                start: Instant::now(),
                reciclados: Reciclados::default(),
                solo_cambios: false,
                video: None,
            },
        )
        .expect("no se ha podido arrancar la captura de la ventana");

        let hasta = Instant::now() + Duration::from_millis(600);
        let mut ultimo = None;
        while Instant::now() < hasta {
            paso = (paso + 1) % 2;
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    region.x + paso,
                    region.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            if let Ok(frame) = receiver.recv_timeout(Duration::from_millis(30)) {
                ultimo = Some(frame);
            }
        }
        stop.store(true, Ordering::Relaxed);
        let _ = control.stop();
        ultimo
    }

    /// Cuantos pixeles de ese fotograma son magenta, en tanto por ciento.
    fn cuanto_magenta(frame: &CapturedFrame) -> f32 {
        let total = frame.bgra.len() / 4;
        if total == 0 {
            return 0.0;
        }
        let magenta = frame
            .bgra
            .chunks_exact(4)
            .filter(|p| p[0] > 200 && p[1] < 60 && p[2] > 200)
            .count();
        magenta as f32 * 100.0 / total as f32
    }

    /// **Lo que promete grabar una ventana: que lo de delante no sale.**
    ///
    /// Se abren dos ventanas en el mismo sitio, una magenta debajo y una verde encima que
    /// la tapa entera. Grabando la PANTALLA ahi solo se ve verde, que es el problema de
    /// siempre: un aviso que salta encima se cuela en el video. Grabando la VENTANA
    /// magenta, Windows la compone aparte y lo que sale es magenta.
    ///
    ///     cargo test --lib grabar_una_ventana -- --ignored --nocapture
    #[test]
    #[ignore = "abre dos ventanas en la pantalla y graba un trozo: se corre a mano"]
    fn grabar_una_ventana_tapada_la_graba_a_ella_y_no_a_lo_de_delante() {
        let region = Rect { x: 0, y: 0, width: 160, height: 120 };
        let abajo = ventana_magenta(region);
        std::thread::sleep(Duration::from_millis(300));

        let suyo = graba_la_ventana(abajo, region).expect("sin fotogramas de la ventana");
        let antes = cuanto_magenta(&suyo);
        println!("sin nada delante: {antes:.1}% magenta");
        assert!(antes > 50.0, "la ventana no se graba ni estando a la vista: {antes:.1}%");

        // Y ahora una verde del mismo tamanno encima, que la tapa entera.
        let encima = ventana_tapadera(region);
        std::thread::sleep(Duration::from_millis(400));

        // La pantalla de esa esquina ya no tiene magenta: lo de delante manda.
        let de_la_pantalla = sale_el_magenta(region, abajo);

        let tapada = graba_la_ventana(abajo, region).expect("sin fotogramas con la tapadera");
        let despues = cuanto_magenta(&tapada);
        println!("con la verde delante: {despues:.1}% magenta");

        unsafe {
            let _ = DestroyWindow(HWND(encima as *mut core::ffi::c_void));
            let _ = DestroyWindow(HWND(abajo as *mut core::ffi::c_void));
        }

        assert!(
            !de_la_pantalla,
            "la tapadera no esta tapando: esta prueba no prueba nada asi"
        );
        assert!(
            despues > 50.0,
            "tapada, la grabacion de la ventana ha salido con {despues:.1}% de lo suyo: \
             se esta grabando lo de delante y no la ventana"
        );
    }

    /// **El estudio sigue a la ventana cuando se mueve.**
    ///
    /// Los aros de clic y el rastro del raton se guardan en coordenadas de lo que se
    /// graba, restando la esquina de la zona. Grabando una VENTANA esa esquina cambia en
    /// cuanto alguien la arrastra, asi que se pregunta en cada muestra: si se guardara la
    /// del principio, al mover la ventana los aros saldrian corridos justo lo que se movio.
    ///
    ///     cargo test --lib la_esquina_sigue -- --ignored --nocapture
    #[test]
    #[ignore = "abre una ventana en la pantalla y la mueve: se corre a mano"]
    fn la_esquina_sigue_a_la_ventana_cuando_se_mueve() {
        use crate::record::anotador::esquina_de_la_ventana;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        };

        let region = Rect { x: 40, y: 40, width: 160, height: 120 };
        let ventana = ventana_magenta(region);
        std::thread::sleep(Duration::from_millis(250));

        let antes = esquina_de_la_ventana(ventana).expect("sin esquina al empezar");
        println!("esquina al empezar: {antes:?}");

        // Se mueve 120 px a la derecha y 60 hacia abajo, como haria cualquiera.
        let hwnd = HWND(ventana as *mut core::ffi::c_void);
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                None,
                region.x + 120,
                region.y + 60,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        std::thread::sleep(Duration::from_millis(250));
        let despues = esquina_de_la_ventana(ventana).expect("sin esquina despues de mover");
        println!("esquina despues de mover: {despues:?}");

        unsafe {
            let _ = DestroyWindow(hwnd);
        }

        let (dx, dy) = (despues.0 - antes.0, despues.1 - antes.1);
        assert!(
            (dx - 120).abs() <= 2 && (dy - 60).abs() <= 2,
            "la esquina tenia que moverse 120 x 60 y se ha movido {dx} x {dy}"
        );
    }

    /// Y si la ventana ya no esta, no hay esquina: quien pregunta se queda con la ultima
    /// que supo, que es mejor que mandar todos los aros al cero de la pantalla.
    #[test]
    fn una_ventana_que_no_existe_no_da_esquina() {
        use crate::record::anotador::esquina_de_la_ventana;
        assert!(esquina_de_la_ventana(0).is_none());
        assert!(esquina_de_la_ventana(0x7FFF_FFFF).is_none());
    }

    /// Una ventana verde del mismo tamanno, para ponerla encima.
    fn ventana_tapadera(region: Rect) -> isize {
        const CLASE_VERDE: &[u16] = &[
            b'w' as u16, b's' as u16, b'x' as u16, b't' as u16, b'a' as u16, b'p' as u16, 0,
        ];
        let instancia = unsafe { GetModuleHandleW(None) }.expect("sin instancia");
        let clase = WNDCLASSW {
            hInstance: instancia.into(),
            lpszClassName: PCWSTR(CLASE_VERDE.as_ptr()),
            lpfnWndProc: Some(procedimiento),
            hbrBackground: unsafe { CreateSolidBrush(COLORREF(0x0000_FF00)) },
            ..Default::default()
        };
        let _ = unsafe { RegisterClassW(&clase) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                PCWSTR(CLASE_VERDE.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                region.x,
                region.y,
                region.width as i32,
                region.height as i32,
                None,
                None,
                Some(instancia.into()),
                None,
            )
        }
        .expect("no se ha podido abrir la tapadera");
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        hwnd.0 as isize
    }

    /// La prueba de que el arreglo sirve de algo: una ventana marcada como fuera de la
    /// captura NO sale en lo que graba winshotx, y la misma ventana sin marcar SI sale.
    ///
    /// Esta ignorada porque abre una ventana en la pantalla de quien la corra y graba
    /// medio segundo de esa esquina: no es para una maquina de integracion, es para
    /// comprobar a mano que Windows sigue cumpliendo.
    ///
    ///     cargo test --lib una_ventana_excluida -- --ignored --nocapture
    #[test]
    #[ignore = "abre una ventana en la pantalla y graba un trozo: se corre a mano"]
    fn una_ventana_excluida_no_sale_en_lo_que_se_graba() {
        let region = Rect { x: 0, y: 0, width: 160, height: 120 };
        let ventana = ventana_magenta(region);
        std::thread::sleep(Duration::from_millis(300));

        assert!(
            sale_el_magenta(region, ventana),
            "sin excluirla tiene que salir, o esta prueba no prueba nada"
        );

        assert!(
            crate::platform::window_style::fuera_de_la_captura_hwnd(ventana, true),
            "Windows no ha aceptado sacarla de la captura"
        );
        std::thread::sleep(Duration::from_millis(300));
        let sigue = sale_el_magenta(region, ventana);

        unsafe {
            let _ = DestroyWindow(HWND(ventana as *mut core::ffi::c_void));
        }
        assert!(!sigue, "la ventana excluida se sigue colando en la grabacion");
    }
}
