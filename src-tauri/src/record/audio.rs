//! El sonido que sale por los altavoces, capturado para meterlo en el MP4.
//!
//! Windows lo llama *loopback*: en vez de grabar de un microfono, se abre el altavoz por
//! defecto y se pide lo que ESTA SONANDO. No hay que pedir permiso ni desviar nada, y el
//! usuario sigue oyendo su musica igual mientras se graba.
//!
//! `windows-capture` no trae el audio: entrega imagen y punto. Lo que se saca de aqui se
//! le pasa despues al codificador con `send_audio_buffer`.

#![cfg(windows)]

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

use crate::error::{AppError, Result};

/// De donde sale el sonido que se graba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fuentes {
    /// Lo que suena por los altavoces.
    pub sistema: bool,
    /// Lo que entra por el microfono.
    pub microfono: bool,
}

impl Fuentes {
    pub fn ninguna(&self) -> bool {
        !self.sistema && !self.microfono
    }
}

/// Como viene el sonido. Vive en `mezcla`, que no depende de Windows, porque lo usan las dos.
pub use super::mezcla::Formato;

/// Un trozo de sonido tal y como lo entrega Windows, con el momento en que empieza.
pub struct Trozo {
    /// Lo del maestro: el sonido del PC si se graba, y si no, el microfono.
    pub datos: Vec<u8>,
    /// S11 (pistas): la voz que cae en este mismo rato, cuando el microfono acompanna al
    /// sistema. Ya viene en el formato del maestro y mide lo mismo que `datos`, rellena de
    /// silencio si el microfono iba con retraso: asi las dos pistas van en el mismo reloj y
    /// se pueden grabar en dos archivos sin que la voz se despegue. `None` si se graba una
    /// fuente sola.
    pub voz: Option<Vec<u8>>,
    /// Desde que empezo la grabacion, en cien nanosegundos.
    pub desde_el_inicio: i64,
}

impl Trozo {
    /// Las dos fuentes sumadas, como se grababa todo hasta la 0.4.0. Es lo que sigue yendo
    /// a la repeticion instantanea y a la vista previa en vivo, que no separan nada.
    pub fn mezcla(&self) -> Cow<'_, [u8]> {
        match &self.voz {
            None => Cow::Borrowed(&self.datos),
            Some(voz) => {
                let mut muestras = super::mezcla::como_flotantes(&self.datos);
                super::mezcla::sumar(&mut muestras, &super::mezcla::como_flotantes(voz));
                Cow::Owned(super::mezcla::como_bytes(&muestras))
            }
        }
    }
}

/// La captura en marcha. Al soltarla se para el hilo y se cierra todo.
pub struct Captura {
    parar: Arc<AtomicBool>,
    hilo: Option<std::thread::JoinHandle<()>>,
    pub formato: Formato,
    /// S11 (pistas): lo que se pidio. El maestro es el sistema si esta, y si no, el
    /// microfono. Si el microfono acompannante no se llega a abrir, sus trozos llegan sin
    /// `voz`: lo que dice si hay voz es lo que llega, no lo que se pidio.
    pub fuentes: Fuentes,
    pub trozos: Receiver<Trozo>,
}

impl Captura {
    /// Que deje de oír YA, sin esperar al hilo: lo que ya se oyó sigue en `trozos`. Es lo
    /// que se hace al pulsar «parar», aunque al escritor le queden fotogramas por guardar.
    pub fn avisar(&self) {
        self.parar.store(true, Ordering::Relaxed);
    }

    /// Si ya se le ha dicho que pare.
    pub fn avisada(&self) -> bool {
        self.parar.load(Ordering::Relaxed)
    }

    /// Pide que pare y espera a que el hilo cierre COM antes de seguir.
    pub fn parar(mut self) {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(hilo) = self.hilo.take() {
            let _ = hilo.join();
        }
    }

    /// Una captura sin aparatos: los trozos los manda la prueba por el canal que devuelve.
    #[cfg(test)]
    pub fn de_mentira(formato: Formato, fuentes: Fuentes) -> (Sender<Trozo>, Captura) {
        let (tx, rx) = mpsc::channel::<Trozo>();
        let captura = Captura {
            parar: Arc::new(AtomicBool::new(false)),
            hilo: None,
            formato,
            fuentes,
            trozos: rx,
        };
        (tx, captura)
    }
}

impl Drop for Captura {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(hilo) = self.hilo.take() {
            let _ = hilo.join();
        }
    }
}

/// Cada cuanto se recoge lo que haya sonando. Con menos, el hilo se pasa el dia
/// despertandose para nada; con mucho mas, el bufer de Windows se llena y se pierde audio.
const CADA: std::time::Duration = std::time::Duration::from_millis(10);

/// Lo que se le pide a Windows de colchon: dos decimas. Si el hilo se retrasa mas que
/// esto, Windows tira lo viejo y avisa con su marca de discontinuidad.
const COLCHON_100NS: i64 = 2_000_000;

/// Cuanto puede quedarse lo escrito por detras del reloj de la maquina antes de rellenar
/// con silencio. Una decima: el maestro entrega cada diez milisegundos y su reloj no es el
/// de la maquina, asi que por debajo de esto no hay sequia, hay jitter, y rellenar ahi
/// meteria silencios en mitad de una cancion. Por encima, el altavoz se ha callado de
/// verdad y lo que falta es silencio de verdad.
const SEQUIA: Duration = Duration::from_millis(100);

/// Abre el altavoz por defecto y empieza a recoger lo que suena.
///
/// Devuelve el formato antes de arrancar el hilo a proposito: quien codifica necesita
/// saber cuantos canales y a que frecuencia ANTES de que llegue el primer trozo.
///
/// `pausa` es la misma bandera que para la imagen: mientras este puesta, lo que suene se
/// lee y se tira. Se tiene que seguir leyendo, porque si no el bufer de Windows se llena y
/// al reanudar llega con su marca de discontinuidad; pero no puede llegar al archivo. La
/// imagen en pausa no avanza, y el sonido tiene que quedarse en el mismo sitio que ella.
pub fn empezar(fuentes: Fuentes, pausa: Arc<AtomicBool>) -> Result<Captura> {
    let (formato_tx, formato_rx) = mpsc::channel::<Result<Formato>>();
    let (tx, rx) = mpsc::channel::<Trozo>();
    let parar = Arc::new(AtomicBool::new(false));
    let bandera = Arc::clone(&parar);

    // Todo el trabajo de COM vive en su propio hilo, del principio al fin: los objetos de
    // audio pertenecen al hilo que los crea y no se pueden pasear por otros.
    let hilo = std::thread::spawn(move || {
        let resultado = capturar(fuentes, &formato_tx, &tx, &bandera, &pausa);
        if let Err(error) = resultado {
            // Si falla despues de haber dado el formato, ya no hay a quien contarselo por
            // el canal: se deja escrito y la grabacion sigue, muda.
            eprintln!("[winshotx] el audio del sistema se ha cortado: {error}");
        }
    });

    let formato = formato_rx
        .recv()
        .map_err(|_| AppError::Msg("el hilo de audio no ha llegado a arrancar".into()))??;

    Ok(Captura {
        parar,
        hilo: Some(hilo),
        formato,
        fuentes,
        trozos: rx,
    })
}

fn capturar(
    fuentes: Fuentes,
    formato_tx: &Sender<Result<Formato>>,
    tx: &Sender<Trozo>,
    parar: &AtomicBool,
    pausa: &AtomicBool,
) -> Result<()> {
    // El guardian cierra COM pase lo que pase: sin esto, un error a medio camino deja el
    // hilo con COM inicializado y la siguiente grabacion se encuentra el estropicio.
    let _com = Com::inicializar()?;

    // El maestro es el que marca el ritmo y el formato del MP4: el sistema si esta, y si
    // no, el microfono. Solo el maestro decide cuando sale un trozo; lo del otro se le
    // suma encima. Con dos relojes independientes marcando el compas, el sonido se
    // desalinearia sin remedio a los pocos segundos.
    let maestro = if fuentes.sistema {
        Dispositivo::Altavoz
    } else {
        Dispositivo::Microfono
    };
    let (cliente, captura, formato) = match unsafe { abrir(maestro) } {
        Ok(abierto) => abierto,
        Err(error) => {
            let _ = formato_tx.send(Err(error));
            return Ok(());
        }
    };
    if formato_tx.send(Ok(formato)).is_err() {
        return Ok(());
    }

    // El acompannante, si se han pedido los dos. Que falle no para la grabacion: es peor
    // quedarse sin video por no tener microfono que grabar sin voz.
    //
    // Con los dos a la vez, el micro oye los altavoces: se abre en el modo en que Windows le
    // quita ese eco, y si este Windows o este micro no lo tienen, como siempre.
    let mut acompannante = if fuentes.sistema && fuentes.microfono {
        let abierto = unsafe { abrir(Dispositivo::MicrofonoSinEco) }.or_else(|error| {
            eprintln!("[winshotx] el micrófono va sin el quitaeco de Windows: {error}");
            unsafe { abrir(Dispositivo::Microfono) }
        });
        match abierto {
            Ok((cliente_mic, captura_mic, formato_mic)) => {
                match unsafe { cliente_mic.Start() } {
                    Ok(()) => Some(Acompannante {
                        cliente: cliente_mic,
                        captura: captura_mic,
                        formato: formato_mic,
                        pendiente: Vec::new(),
                    }),
                    Err(error) => {
                        eprintln!("[winshotx] el microfono no arranca: {error}");
                        None
                    }
                }
            }
            Err(error) => {
                eprintln!("[winshotx] sin microfono: {error}");
                None
            }
        }
    } else {
        None
    };
    unsafe { cliente.Start() }.map_err(|e| AppError::Msg(format!("no arranca el audio: {e}")))?;

    // El reloj de pared de la grabacion, descontando las pausas. Es el que manda cuando el
    // maestro se calla: ver `SEQUIA`.
    let mut reloj = RelojDeGrabacion::arrancar(Instant::now());
    let mut escritos: usize = 0;
    while !parar.load(Ordering::Relaxed) {
        std::thread::sleep(CADA);
        let en_pausa = pausa.load(Ordering::Relaxed);
        reloj.apuntar_pausa(en_pausa, Instant::now());

        // 1. Lo que el maestro haya entregado: son sus muestras y su ritmo, y mientras
        //    entregue, manda el.
        let mut llego_algo = false;
        loop {
            let disponible = unsafe { captura.GetNextPacketSize() }
                .map_err(|e| AppError::Msg(format!("no se puede leer el audio: {e}")))?;
            if disponible == 0 {
                break;
            }

            let mut datos = std::ptr::null_mut();
            let mut instantes = 0u32;
            let mut banderas = 0u32;
            unsafe {
                captura.GetBuffer(&mut datos, &mut instantes, &mut banderas, None, None)
            }
            .map_err(|e| AppError::Msg(format!("no se puede coger el audio: {e}")))?;

            let bytes = instantes as usize * formato.bytes_por_instante() as usize;
            // AUDCLNT_BUFFERFLAGS_SILENT vale 2: Windows dice "aqui no suena nada" y no se
            // molesta en rellenar el bufer. Hay que meter el silencio a mano, porque si no
            // el sonido se adelanta y se despega de la imagen.
            let trozo = if banderas & 0x2 != 0 || datos.is_null() {
                vec![0u8; bytes]
            } else {
                unsafe { std::slice::from_raw_parts(datos, bytes) }.to_vec()
            };
            unsafe { captura.ReleaseBuffer(instantes) }
                .map_err(|e| AppError::Msg(format!("no se puede soltar el audio: {e}")))?;
            llego_algo = true;

            // En pausa se tira lo leido, del sistema y del microfono. `escritos` no avanza,
            // asi que el siguiente trozo que si se mande sigue pegado al anterior: para el
            // codificador y para el archivo en crudo la pausa no ha existido, que es
            // exactamente lo que le pasa a la imagen. Antes el sonido de la pausa se
            // escribia igual y, tras reanudar, el video iba por delante del audio tantos
            // segundos como hubiera durado la pausa.
            if en_pausa {
                if let Some(mic) = acompannante.as_mut() {
                    let _ = unsafe { leer_todo(&mic.captura, mic.formato) };
                    mic.pendiente.clear();
                }
                continue;
            }

            if !emitir(trozo, formato, acompannante.as_mut(), &mut escritos, tx) {
                // Ya no hay nadie escuchando: la grabacion ha terminado.
                break;
            }
        }
        if en_pausa {
            continue;
        }

        // 2. Y si el maestro se ha callado, manda el reloj de pared: se emite el silencio
        //    que falta hasta ahora mismo, con la voz del microfono encima.
        //
        //    El loopback de Windows entrega lo que ESTA SONANDO, y cuando no suena nada no
        //    entrega nada: ni silencio, ni paquetes. Hasta el 17 de septiembre de 2026 eso
        //    significaba dos cosas, las dos malas: que un tutorial narrado sin musica de
        //    fondo salia MUDO (la voz solo se leia encima de los paquetes del altavoz, y no
        //    habia paquetes), y que cuando por fin sonaba algo el sonido iba por detras de
        //    la imagen tanto como hubiera durado el silencio, porque el reloj del sonido
        //    cuenta bytes entregados. Se probo el remedio de OBS (reproducir silencio por el
        //    altavoz para que el loopback no se calle) y en esta maquina no despierta nada:
        //    cero paquetes, medido con ceros y con ruido inaudible. Asi que el silencio se
        //    escribe desde aqui, medido con el reloj de la maquina, que es el mismo que
        //    llevan los fotogramas.
        if !llego_algo {
            let emitido = formato.duracion(escritos);
            if let Some(instantes) =
                instantes_que_faltan(reloj.transcurrido(Instant::now()), emitido, formato.muestras_por_segundo)
            {
                let silencio = vec![0u8; instantes * formato.bytes_por_instante() as usize];
                let _ = emitir(silencio, formato, acompannante.as_mut(), &mut escritos, tx);
            }
        }
    }

    let _ = unsafe { cliente.Stop() };
    if let Some(mic) = acompannante.as_ref() {
        let _ = unsafe { mic.cliente.Stop() };
    }
    Ok(())
}

/// Manda un trozo con su voz al lado y avanza el reloj de lo escrito.
///
/// Devuelve `false` cuando ya no hay nadie escuchando: la grabacion ha terminado.
fn emitir(
    trozo: Vec<u8>,
    formato: Formato,
    mic: Option<&mut Acompannante>,
    escritos: &mut usize,
    tx: &Sender<Trozo>,
) -> bool {
    // `voz_del_trozo` coge del microfono justo lo que dura este trozo; si el microfono va
    // con retraso, lo que falte se queda en silencio y el sistema se sigue oyendo entero.
    let voz = mic.map(|mic| voz_del_trozo(trozo.len() / 4, formato, mic));
    let desde_el_inicio = formato.duracion_de(*escritos);
    *escritos += trozo.len();
    tx.send(Trozo {
        datos: trozo,
        voz,
        desde_el_inicio,
    })
    .is_ok()
}

/// Cuantos instantes de silencio hay que emitir para que lo escrito alcance al reloj.
///
/// `None` mientras la diferencia no llegue a `SEQUIA`. Va aparte y sin tocar ningun
/// aparato para poder probar la cuenta, que es la que decide si el sonido va pegado a la
/// imagen cuando el altavoz se calla.
fn instantes_que_faltan(reloj: Duration, emitido: Duration, muestras_por_segundo: u32) -> Option<usize> {
    let falta = reloj.checked_sub(emitido)?;
    if falta < SEQUIA {
        return None;
    }
    Some((falta.as_nanos() * u128::from(muestras_por_segundo) / 1_000_000_000) as usize)
}

/// El reloj de pared de la grabacion, descontando lo que haya durado en pausa.
///
/// Los instantes entran por parametro para poder probarlo con tiempos inventados.
struct RelojDeGrabacion {
    arranque: Instant,
    pausado: Duration,
    pausa_desde: Option<Instant>,
}

impl RelojDeGrabacion {
    fn arrancar(ahora: Instant) -> Self {
        Self {
            arranque: ahora,
            pausado: Duration::ZERO,
            pausa_desde: None,
        }
    }

    /// Se le dice en cada vuelta si se esta en pausa; el apunta cuando empieza y acaba.
    fn apuntar_pausa(&mut self, en_pausa: bool, ahora: Instant) {
        match (en_pausa, self.pausa_desde) {
            (true, None) => self.pausa_desde = Some(ahora),
            (false, Some(desde)) => {
                self.pausado += ahora.saturating_duration_since(desde);
                self.pausa_desde = None;
            }
            _ => {}
        }
    }

    /// Lo que ha pasado de verdad grabando: sin las pausas cerradas ni la que este abierta.
    fn transcurrido(&self, ahora: Instant) -> Duration {
        let en_curso = self
            .pausa_desde
            .map(|desde| ahora.saturating_duration_since(desde))
            .unwrap_or_default();
        ahora
            .saturating_duration_since(self.arranque)
            .saturating_sub(self.pausado + en_curso)
    }
}

/// El microfono cuando acompanna al sistema, con lo que le sobro de la ultima vuelta.
struct Acompannante {
    cliente: IAudioClient,
    captura: IAudioCaptureClient,
    formato: Formato,
    /// Muestras ya adaptadas al formato del maestro y todavia sin gastar.
    pendiente: Vec<f32>,
}

/// La voz que le toca a un trozo del maestro de `cuantas` muestras, en bytes de coma flotante.
///
/// El microfono se lee entero cada vez y se guarda en `pendiente`, ya convertido al
/// formato del maestro. De ahi se gasta exactamente lo que dura este trozo: ni mas, para
/// no adelantar la voz, ni menos, para no irla acumulando.
///
/// Hasta la 0.4.0 esto se sumaba encima del trozo del sistema (`mezclar_encima`) y la voz
/// ya no se podia separar. S11 (pistas): ahora va aparte y del mismo largo.
fn voz_del_trozo(cuantas: usize, formato: Formato, mic: &mut Acompannante) -> Vec<u8> {
    if let Some(nuevas) = unsafe { leer_todo(&mic.captura, mic.formato) } {
        mic.pendiente
            .extend(super::mezcla::adaptar(&nuevas, mic.formato, formato));
    }
    // Si el microfono va por delante (su reloj corre un pelin mas rapido que el del
    // maestro), lo pendiente creceria toda la tarde y la voz llegaria cada vez mas tarde.
    // Se tira lo mas viejo y se deja medio segundo, que es mas que cualquier retraso
    // normal entre los dos aparatos. Con el anillo puesto esto corre horas.
    let tope = formato.muestras_por_segundo as usize * usize::from(formato.canales.max(1)) / 2;
    let voz = sacar_voz(&mut mic.pendiente, cuantas, tope);
    #[cfg(test)]
    COLA_DE_LA_VOZ.store(mic.pendiente.len(), Ordering::Relaxed);
    super::mezcla::como_bytes(&voz)
}

/// Lo que quedaba esperando en `pendiente` tras el ultimo trozo, en muestras. Solo existe en
/// las pruebas: es el retraso que la voz arrastra respecto al sonido del PC.
#[cfg(test)]
static COLA_DE_LA_VOZ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Saca de lo pendiente justo `cuantas` muestras, con silencio al final si no llegan, y
/// antes tira lo mas viejo de lo que pase de `tope`. Sin aparatos, para poder probarlo.
fn sacar_voz(pendiente: &mut Vec<f32>, cuantas: usize, tope: usize) -> Vec<f32> {
    if pendiente.len() > tope {
        let sobra = pendiente.len() - tope;
        pendiente.drain(..sobra);
    }
    let hay = cuantas.min(pendiente.len());
    let mut voz: Vec<f32> = pendiente.drain(..hay).collect();
    voz.resize(cuantas, 0.0);
    voz
}

/// Vacia el bufer de un dispositivo y devuelve sus muestras, o `None` si no habia nada.
unsafe fn leer_todo(captura: &IAudioCaptureClient, formato: Formato) -> Option<Vec<f32>> {
    let mut todo: Vec<f32> = Vec::new();
    loop {
        let disponible = unsafe { captura.GetNextPacketSize() }.ok()?;
        if disponible == 0 {
            break;
        }
        let mut datos = std::ptr::null_mut();
        let mut instantes = 0u32;
        let mut banderas = 0u32;
        unsafe { captura.GetBuffer(&mut datos, &mut instantes, &mut banderas, None, None) }.ok()?;
        let bytes = instantes as usize * formato.bytes_por_instante() as usize;
        if banderas & 0x2 != 0 || datos.is_null() {
            todo.extend(std::iter::repeat_n(
                0.0,
                bytes / std::mem::size_of::<f32>(),
            ));
        } else {
            let crudo = unsafe { std::slice::from_raw_parts(datos, bytes) };
            todo.extend(super::mezcla::como_flotantes(crudo));
        }
        let _ = unsafe { captura.ReleaseBuffer(instantes) };
    }
    (!todo.is_empty()).then_some(todo)
}

/// Que aparato se abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dispositivo {
    /// Los altavoces, en modo loopback: se graba lo que ESTA SONANDO.
    Altavoz,
    /// El microfono, que se graba como cualquier entrada, sin loopback.
    Microfono,
    /// El microfono en modo comunicaciones, el de las videollamadas: Windows le quita lo que
    /// oye de los altavoces mientras graba (`pedir_el_quitaeco`). Se pide solo cuando se graba
    /// a la vez el sonido del PC, que es cuando el micro lo mete otra vez.
    MicrofonoSinEco,
}

/// Pone el micro en modo comunicaciones antes de abrirlo, que es en el que Windows le pasa su
/// quitaeco: el mismo que usan las videollamadas, que compara en directo con lo que sale por el
/// altavoz y se adapta a lo que el micro haga por dentro.
///
/// Por qué no basta con `record::eco`, que lo quita al acabar: la Insta360 Link 2 Pro de Munito
/// limpia su sonido por su cuenta (sube y baja el volumen sola y corta lo flojo), y lo que entrega
/// ya no se parece lo bastante a lo que sonó para restarlo: 5 dB menos de eco, cuando la
/// simulación daba 27 (30-nov-2026, trampa 56). En su equipo Windows ofrece en este modo el
/// quitaeco, la limpieza de ruido y el haz de micrófonos, los tres encendidos
/// (`ver_si_windows_tiene_quitaeco`).
///
/// Lo que Windows hace al entrar en una llamada, bajar un 80 % lo demás, va por el papel del
/// aparato y no por este modo: lo dispara quien abre el de comunicaciones (`eCommunications`), y
/// aquí se abre el de siempre (`eConsole`). `SetDuckingPreference` no sirve para evitarlo desde
/// un micro: es para que un sonido no se deje bajar, y en una entrada da `AUDCLNT_E_WRONG_ENDPOINT_TYPE`.
unsafe fn pedir_el_quitaeco(cliente: &IAudioClient) -> Result<()> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        AudioCategory_Communications, AudioClientProperties, IAudioClient2, AUDCLNT_STREAMOPTIONS_NONE,
    };
    let cliente2: IAudioClient2 = cliente
        .cast()
        .map_err(|e| AppError::Msg(format!("este Windows no tiene modo comunicaciones: {e}")))?;
    let propiedades = AudioClientProperties {
        cbSize: std::mem::size_of::<AudioClientProperties>() as u32,
        bIsOffload: false.into(),
        eCategory: AudioCategory_Communications,
        Options: AUDCLNT_STREAMOPTIONS_NONE,
    };
    cliente2
        .SetClientProperties(&propiedades)
        .map_err(|e| AppError::Msg(format!("el micrófono no acepta el modo comunicaciones: {e}")))
}

/// Le dice al quitaeco qué altavoz escuchar: el que suena, que es el que se graba. Sin esto usa
/// el de comunicaciones, que en el equipo de Munito es otro (el monitor). Windows 11 en adelante;
/// donde no exista, se queda con el suyo.
unsafe fn darle_el_altavoz_al_quitaeco(enumerador: &IMMDeviceEnumerator, cliente: &IAudioClient) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::IAcousticEchoCancellationControl;
    let Ok(control) = cliente.GetService::<IAcousticEchoCancellationControl>() else {
        return;
    };
    let Ok(altavoz) = enumerador.GetDefaultAudioEndpoint(eRender, eConsole) else {
        return;
    };
    if let Ok(id) = altavoz.GetId() {
        if let Err(error) = control.SetEchoCancellationRenderEndpoint(PCWSTR(id.0)) {
            eprintln!("[winshotx] el quitaeco de Windows no escucha el altavoz que suena: {error}");
        }
        CoTaskMemFree(Some(id.0 as *const _));
    }
}

/// Abre el aparato que se le pida y devuelve con que formato esta trabajando.
unsafe fn abrir(que: Dispositivo) -> Result<(IAudioClient, IAudioCaptureClient, Formato)> {
    let enumerador: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        .map_err(|e| AppError::Msg(format!("no se encuentran los dispositivos de sonido: {e}")))?;
    // `eRender` es la salida (los altavoces) y `eCapture` la entrada (el microfono).
    // `eConsole` es el uso normal, no el de comunicaciones: es el que sigue al aparato que
    // el usuario tiene puesto en Windows.
    let (flujo, nombre) = match que {
        Dispositivo::Altavoz => (eRender, "altavoz"),
        Dispositivo::Microfono | Dispositivo::MicrofonoSinEco => (eCapture, "micrófono"),
    };
    let dispositivo = enumerador
        .GetDefaultAudioEndpoint(flujo, eConsole)
        .map_err(|e| AppError::Msg(format!("no hay {nombre} por defecto: {e}")))?;

    let cliente: IAudioClient = dispositivo
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| AppError::Msg(format!("no se puede abrir el {nombre}: {e}")))?;
    if que == Dispositivo::MicrofonoSinEco {
        pedir_el_quitaeco(&cliente)?;
    }

    let formato_ptr = cliente
        .GetMixFormat()
        .map_err(|e| AppError::Msg(format!("no se sabe en qué formato suena: {e}")))?;
    // El formato lo reserva Windows y hay que devolverlo, tanto si esto sale bien como si
    // no: se copia lo que interesa y se suelta en el acto.
    let formato = Formato {
        canales: (*formato_ptr).nChannels,
        muestras_por_segundo: (*formato_ptr).nSamplesPerSec,
        bits_por_muestra: (*formato_ptr).wBitsPerSample,
    };

    // El loopback ("dame lo que esta sonando") solo existe para una salida. Pedirselo a
    // un microfono lo rechaza: una entrada ya se graba de por si.
    let banderas = match que {
        Dispositivo::Altavoz => AUDCLNT_STREAMFLAGS_LOOPBACK,
        Dispositivo::Microfono | Dispositivo::MicrofonoSinEco => 0,
    };
    let inicio = cliente.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        banderas,
        COLCHON_100NS,
        0,
        formato_ptr,
        None,
    );
    CoTaskMemFree(Some(formato_ptr as *const _));
    inicio.map_err(|e| AppError::Msg(format!("no se puede escuchar el {nombre}: {e}")))?;
    if que == Dispositivo::MicrofonoSinEco {
        darle_el_altavoz_al_quitaeco(&enumerador, &cliente);
    }

    let captura: IAudioCaptureClient = cliente
        .GetService()
        .map_err(|e| AppError::Msg(format!("no se puede leer del {nombre}: {e}")))?;

    Ok((cliente, captura, formato))
}

/// COM inicializado mientras viva, y cerrado al soltarlo.
struct Com;

impl Com {
    fn inicializar() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| AppError::Msg(format!("no se puede preparar el sonido: {e}")))?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// Pasa el sonido de coma flotante a enteros de 16 bits.
///
/// El mezclador de Windows entrega el sonido en coma flotante de 32 bits, y el
/// codificador AAC quiere enteros de 16. Sin esta conversion el MP4 sale con la pista
/// muda o con un chirrido, que es peor que no tener sonido.
pub fn a_pcm16(flotantes: &[u8]) -> Vec<u8> {
    let mut salida = Vec::with_capacity(flotantes.len() / 2);
    for muestra in flotantes.chunks_exact(4) {
        let valor = f32::from_le_bytes([muestra[0], muestra[1], muestra[2], muestra[3]]);
        // Se recorta a [-1, 1] antes de escalar: una muestra por encima de uno daria la
        // vuelta al convertirla y sonaria como un chasquido.
        let recortado = valor.clamp(-1.0, 1.0);
        let entero = (recortado * i16::MAX as f32) as i16;
        salida.extend_from_slice(&entero.to_le_bytes());
    }
    salida
}

/// El formato que de verdad se le entrega al codificador, ya en enteros de 16 bits.
pub fn formato_para_el_mp4(origen: Formato) -> Formato {
    Formato {
        bits_por_muestra: 16,
        ..origen
    }
}

/// Deja el formato en la estructura que espera Windows para los medios. La necesita el
/// codificador para saber que le esta entrando.
pub fn como_waveformat(formato: Formato) -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT, que es lo que da el mezclador de Windows
        nChannels: formato.canales,
        nSamplesPerSec: formato.muestras_por_segundo,
        nAvgBytesPerSec: formato.muestras_por_segundo * formato.bytes_por_instante(),
        nBlockAlign: formato.bytes_por_instante() as u16,
        wBitsPerSample: formato.bits_por_muestra,
        cbSize: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Las cuentas del tiempo, que son las que sincronizan el sonido con la imagen. Un
    /// error aqui no se ve: se OYE, y tarde, cuando alguien reproduce el video.
    #[test]
    fn un_segundo_de_sonido_dura_un_segundo() {
        let formato = Formato {
            canales: 2,
            muestras_por_segundo: 48_000,
            bits_por_muestra: 32,
        };
        // Dos canales de cuatro bytes: ocho bytes por instante.
        assert_eq!(formato.bytes_por_instante(), 8);
        // Un segundo entero son 48.000 instantes, o sea 384.000 bytes.
        assert_eq!(formato.duracion_de(384_000), 10_000_000);
        // Y medio segundo, la mitad.
        assert_eq!(formato.duracion_de(192_000), 5_000_000);
        assert_eq!(formato.duracion_de(0), 0);
    }

    /// El mono a 44.100 tambien tiene que salir bien: no todo el mundo tiene el altavoz
    /// en estereo a 48 kHz.
    #[test]
    fn el_mono_a_cuarenta_y_cuatro_mil_cien_tambien_cuadra() {
        let formato = Formato {
            canales: 1,
            muestras_por_segundo: 44_100,
            bits_por_muestra: 16,
        };
        assert_eq!(formato.bytes_por_instante(), 2);
        assert_eq!(formato.duracion_de(88_200), 10_000_000);
    }

    /// El silencio, el maximo y el minimo, que son los tres sitios donde una conversion
    /// mal hecha se oye: un chasquido en cada extremo.
    #[test]
    fn el_sonido_pasa_a_enteros_sin_chasquidos() {
        let mut bytes = Vec::new();
        for valor in [0.0f32, 1.0, -1.0, 0.5, 2.0, -3.0] {
            bytes.extend_from_slice(&valor.to_le_bytes());
        }
        let pcm = a_pcm16(&bytes);
        let leidos: Vec<i16> = pcm
            .chunks_exact(2)
            .map(|p| i16::from_le_bytes([p[0], p[1]]))
            .collect();
        assert_eq!(leidos[0], 0, "el silencio tiene que quedarse en cero");
        assert_eq!(leidos[1], i16::MAX, "el máximo se va al tope");
        assert_eq!(leidos[2], -i16::MAX, "y el mínimo, al otro tope");
        assert_eq!(leidos[3], i16::MAX / 2, "la mitad, a la mitad");
        assert_eq!(leidos[4], i16::MAX, "por encima de uno se recorta, no da la vuelta");
        assert_eq!(leidos[5], -i16::MAX, "y por debajo de menos uno, igual");
        assert_eq!(pcm.len(), bytes.len() / 2, "ocupa la mitad, que es el objetivo");
    }

    /// Por debajo de la sequia no se rellena nada: eso es jitter, no silencio.
    #[test]
    fn por_debajo_de_la_sequia_no_se_rellena() {
        let emitido = Duration::from_millis(1_000);
        assert_eq!(instantes_que_faltan(Duration::from_millis(1_050), emitido, 48_000), None);
        assert_eq!(instantes_que_faltan(Duration::from_millis(1_099), emitido, 48_000), None);
        // Y si lo escrito va por delante del reloj, tampoco: no hay nada que rellenar.
        assert_eq!(instantes_que_faltan(Duration::from_millis(900), emitido, 48_000), None);
    }

    /// Con sequia se rellena JUSTO lo que falta hasta el reloj, ni un instante mas: es lo
    /// que deja el sonido pegado a la imagen cuando el altavoz vuelve a sonar.
    #[test]
    fn con_sequia_se_rellena_justo_lo_que_falta() {
        let emitido = Duration::from_millis(700);
        assert_eq!(
            instantes_que_faltan(Duration::from_millis(1_000), emitido, 48_000),
            Some(14_400),
            "300 ms a 48 kHz son 14.400 instantes"
        );
        assert_eq!(
            instantes_que_faltan(Duration::from_millis(800), emitido, 44_100),
            Some(4_410)
        );
    }

    /// El reloj de la grabacion no cuenta las pausas, ni las cerradas ni la que este
    /// abierta: en pausa la imagen no avanza y el sonido tiene que quedarse con ella.
    #[test]
    fn el_reloj_descuenta_las_pausas() {
        let t0 = Instant::now();
        let en = |ms: u64| t0 + Duration::from_millis(ms);
        let mut reloj = RelojDeGrabacion::arrancar(t0);
        reloj.apuntar_pausa(false, en(500));
        assert_eq!(reloj.transcurrido(en(500)), Duration::from_millis(500));

        reloj.apuntar_pausa(true, en(1_000));
        // A mitad de la pausa: lo de antes de pausar, y nada mas.
        assert_eq!(reloj.transcurrido(en(2_000)), Duration::from_millis(1_000));
        reloj.apuntar_pausa(true, en(2_500));
        reloj.apuntar_pausa(false, en(3_000));
        // Dos segundos de pausa descontados de cuatro de reloj.
        assert_eq!(reloj.transcurrido(en(4_000)), Duration::from_millis(2_000));

        // Una segunda pausa se suma a la primera.
        reloj.apuntar_pausa(true, en(4_000));
        reloj.apuntar_pausa(false, en(4_500));
        assert_eq!(reloj.transcurrido(en(5_000)), Duration::from_millis(2_500));
    }

    /// Un segundo de lo escrito dura un segundo tambien como `Duration`.
    #[test]
    fn la_duracion_como_duration_cuadra() {
        let formato = Formato {
            canales: 2,
            muestras_por_segundo: 48_000,
            bits_por_muestra: 32,
        };
        assert_eq!(formato.duracion(384_000), Duration::from_secs(1));
        assert_eq!(formato.duracion(0), Duration::ZERO);
    }

    /// Con el altavoz CALLADO tiene que seguir llegando sonido (silencio, pero entregado),
    /// porque es lo que mantiene la pista pegada a la imagen. Antes de rellenar por reloj
    /// esto daba cero trozos en tres segundos siempre que no hubiera nada sonando.
    ///
    /// Va con `--ignored` porque necesita un altavoz:
    /// `cargo test --lib el_sonido_sigue_llegando -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita un altavoz de verdad"]
    fn el_sonido_sigue_llegando_con_el_altavoz_callado() {
        let captura = empezar(
            Fuentes { sistema: true, microfono: false },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("no se ha podido abrir el altavoz");
        let formato = captura.formato;
        std::thread::sleep(Duration::from_secs(3));
        let (mut bytes, mut trozos, mut ultimo_inicio) = (0usize, 0u32, 0i64);
        while let Ok(trozo) = captura.trozos.try_recv() {
            assert!(trozo.desde_el_inicio >= ultimo_inicio, "el tiempo del sonido va hacia atras");
            ultimo_inicio = trozo.desde_el_inicio;
            bytes += trozo.datos.len();
            trozos += 1;
        }
        captura.parar();
        let ms = formato.duracion_de(bytes) / 10_000;
        eprintln!("[altavoz callado] {trozos} trozos, {ms} ms de sonido en 3 s de reloj");
        assert!(
            (2_500..=3_300).contains(&ms),
            "en 3 s tendrian que haber llegado unos 3 s de sonido, y han llegado {ms} ms"
        );
    }

    /// Lo mismo con el microfono puesto: es el caso del tutorial narrado sin musica, que
    /// salia MUDO. Aqui no se puede comprobar que se oiga la voz (nadie habla), pero si
    /// que los trozos llegan y que la pista dura lo que dura el reloj.
    ///
    /// `cargo test --lib la_pista_no_se_queda_muda -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita altavoz y microfono de verdad"]
    fn la_pista_no_se_queda_muda_con_microfono_y_altavoz_callado() {
        let captura = empezar(
            Fuentes { sistema: true, microfono: true },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("no se ha podido abrir el sonido");
        let formato = captura.formato;
        std::thread::sleep(Duration::from_secs(3));
        let mut bytes = 0usize;
        while let Ok(trozo) = captura.trozos.try_recv() {
            bytes += trozo.datos.len();
        }
        captura.parar();
        let ms = formato.duracion_de(bytes) / 10_000;
        eprintln!("[voz con altavoz callado] {ms} ms de pista en 3 s de reloj");
        assert!((2_500..=3_300).contains(&ms), "la pista dura {ms} ms y tenia que durar unos 3 s");
    }

    /// Cuanto retraso arrastra la voz respecto al sonido del PC, medido en la cola de
    /// `pendiente` mientras se graban los dos. No hace sonar nada.
    ///
    /// `cargo test --lib el_retraso_de_la_voz -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita altavoz y microfono de verdad"]
    fn el_retraso_de_la_voz() {
        let captura = empezar(
            Fuentes { sistema: true, microfono: true },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("no se ha podido abrir el sonido");
        let formato = captura.formato;
        let por_ms = formato.muestras_por_segundo as f64 * f64::from(formato.canales) / 1000.0;
        for vuelta in 0..16 {
            std::thread::sleep(Duration::from_millis(500));
            while captura.trozos.try_recv().is_ok() {}
            let cola = COLA_DE_LA_VOZ.load(Ordering::Relaxed) as f64 / por_ms;
            eprintln!("[retraso de la voz] {:>5} ms: {cola:.0} ms en cola", (vuelta + 1) * 500);
        }
        captura.parar();
    }

    /// Graba 15 s del PC y del micro a la vez, con lo que este sonando por los altavoces, y les
    /// quita el eco como al parar una grabacion (`pistas::cerrar_las_dos`). Deja en
    /// `%TEMP%\winshotx-eco-de-verdad` el PC, el micro con eco y el micro sin el, para oirlos.
    ///
    /// **Graba el micro de quien esta delante y necesita que suene algo por los altavoces:**
    /// solo con su si en ese momento.
    /// `cargo test --release --lib grabar_el_eco_de_verdad -- --ignored --nocapture`
    #[test]
    #[ignore = "graba el micro y necesita los altavoces sonando"]
    fn grabar_el_eco_de_verdad() {
        use crate::record::pistas::{cerrar_las_dos, EscritorWav};
        let captura = empezar(
            Fuentes { sistema: true, microfono: true },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("no se ha podido abrir el sonido");
        let formato = captura.formato;
        let info = crate::record::AudioInfo {
            channels: formato.canales,
            sample_rate: formato.muestras_por_segundo,
        };
        let dir = std::env::temp_dir().join("winshotx-eco-de-verdad");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut pc = EscritorWav::crear(&dir.join("sonido-pc.wav"), info).unwrap();
        let mut mic = EscritorWav::crear(&dir.join("microfono.wav"), info).unwrap();
        let mut con_eco = EscritorWav::crear(&dir.join("microfono-con-eco.wav"), info).unwrap();
        let fin = Instant::now() + Duration::from_secs(15);
        while Instant::now() < fin {
            if let Ok(trozo) = captura.trozos.recv_timeout(Duration::from_millis(100)) {
                pc.escribir(&a_pcm16(&trozo.datos));
                if let Some(voz) = trozo.voz.as_deref() {
                    mic.escribir(&a_pcm16(voz));
                    con_eco.escribir(&a_pcm16(voz));
                }
            }
        }
        captura.parar();
        con_eco.cerrar();
        let empezar = Instant::now();
        let cerradas = cerrar_las_dos(Some(pc), Some(mic));
        eprintln!(
            "[eco de verdad] {:?} en {:?}; los WAV estan en {}",
            cerradas.eco,
            empezar.elapsed(),
            dir.display()
        );
    }

    /// El micro como lo abre una grabacion con el sonido del PC (`Dispositivo::MicrofonoSinEco`),
    /// contando los efectos que Windows le pone y si estan encendidos.
    unsafe fn abrir_con_quitaeco() -> Result<(IAudioClient, IAudioCaptureClient, Formato)> {
        use windows::Win32::Media::Audio::IAudioEffectsManager;
        let abierto = abrir(Dispositivo::MicrofonoSinEco)?;
        if let Ok(efectos) = abierto.0.GetService::<IAudioEffectsManager>() {
            let mut lista = std::ptr::null_mut();
            let mut cuantos = 0u32;
            if efectos.GetAudioEffects(&mut lista, &mut cuantos).is_ok() {
                for i in 0..cuantos as usize {
                    let efecto = *lista.add(i);
                    let que = match efecto.id {
                        windows::Win32::Media::KernelStreaming::AUDIO_EFFECT_TYPE_ACOUSTIC_ECHO_CANCELLATION => "quitaeco",
                        windows::Win32::Media::KernelStreaming::AUDIO_EFFECT_TYPE_NOISE_SUPPRESSION => "limpieza de ruido",
                        _ => "otro",
                    };
                    eprintln!("[quitaeco] efecto {que} {:?}, estado {:?}", efecto.id, efecto.state);
                }
                CoTaskMemFree(Some(lista as *const _));
            }
        }
        Ok(abierto)
    }

    /// Solo mira si Windows ofrece su quitaeco en el micro por defecto: lo prepara en modo
    /// comunicaciones, lista sus efectos y lo suelta sin arrancarlo, así que no graba nada.
    /// `cargo test --release --lib ver_si_windows_tiene_quitaeco -- --ignored --nocapture`
    #[test]
    #[ignore = "abre la configuracion del microfono de verdad"]
    fn ver_si_windows_tiene_quitaeco() {
        let _com = Com::inicializar().unwrap();
        let (_, _, formato) = unsafe { abrir_con_quitaeco() }.unwrap();
        eprintln!("[quitaeco] formato en modo comunicaciones: {formato:?}");
    }

    /// Graba 15 s a la vez el PC, el micro como siempre y el micro con el quitaeco de Windows.
    ///
    /// Graba el micro de verdad: solo con el sí de Munito y algo sonando por los altavoces.
    /// `cargo test --release --lib probar_el_quitaeco_de_windows -- --ignored --nocapture`
    #[test]
    #[ignore = "graba el microfono de verdad"]
    fn probar_el_quitaeco_de_windows() {
        use crate::record::pistas::EscritorWav;
        let _com = Com::inicializar().unwrap();
        let dir = std::env::temp_dir().join("winshotx-quitaeco-de-windows");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe {
            let pc = abrir(Dispositivo::Altavoz).unwrap();
            let mic = abrir(Dispositivo::Microfono).unwrap();
            let aec = abrir_con_quitaeco().unwrap();
            let todos = [("sonido-pc", &pc), ("microfono", &mic), ("microfono-windows", &aec)];
            for (nombre, (_, _, formato)) in &todos {
                eprintln!("[quitaeco] {nombre}: {formato:?}");
            }
            let mut ondas: Vec<Vec<f32>> = vec![Vec::new(); 3];
            for (_, (cliente, _, _)) in &todos {
                cliente.Start().unwrap();
            }
            let fin = Instant::now() + Duration::from_secs(15);
            while Instant::now() < fin {
                std::thread::sleep(Duration::from_millis(10));
                for (onda, (_, (_, captura, formato))) in ondas.iter_mut().zip(&todos) {
                    if let Some(nuevas) = leer_todo(captura, *formato) {
                        onda.extend(nuevas);
                    }
                }
            }
            for ((nombre, (cliente, _, formato)), onda) in todos.iter().zip(&ondas) {
                let _ = cliente.Stop();
                let info = crate::record::AudioInfo {
                    channels: formato.canales,
                    sample_rate: formato.muestras_por_segundo,
                };
                let mut wav = EscritorWav::crear(&dir.join(format!("{nombre}.wav")), info).unwrap();
                wav.escribir(&a_pcm16(&crate::record::mezcla::como_bytes(onda)));
                wav.cerrar();
            }
        }
        eprintln!("[quitaeco] los WAV estan en {}", dir.display());
    }

    /// Abre el microfono de verdad y comprueba que entrega sonido.
    ///
    /// Va con `--ignored` porque necesita un microfono conectado:
    /// `cargo test --lib escuchar_el_microfono -- --ignored --nocapture`
    ///
    /// Lo que comprueba y no se puede saber leyendo el codigo: que una ENTRADA se abre sin
    /// la bandera de loopback. Con ella puesta, Windows rechaza el dispositivo y el
    /// microfono no graba nada, sin mas explicacion que un codigo de error.
    #[test]
    #[ignore]
    fn escuchar_el_microfono() {
        let captura = empezar(
            Fuentes {
                sistema: false,
                microfono: true,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("abrir el micrófono");
        println!(
            "el micrófono da {} canales a {} Hz y {} bits",
            captura.formato.canales,
            captura.formato.muestras_por_segundo,
            captura.formato.bits_por_muestra
        );
        std::thread::sleep(std::time::Duration::from_millis(600));

        let mut trozos = 0;
        let mut bytes = 0usize;
        while let Ok(trozo) = captura.trozos.try_recv() {
            trozos += 1;
            bytes += trozo.datos.len();
        }
        captura.parar();
        println!(
            "{trozos} trozos, {bytes} bytes, {:.2} s de sonido",
            bytes as f64 / (48_000.0 * 8.0)
        );
        assert!(trozos > 0, "el micrófono no ha entregado ni un trozo");
    }

    /// Los dos a la vez, que es el caso de un tutorial narrado.
    ///
    /// Comprueba lo unico que aqui puede salir mal de verdad: que el trozo mezclado sigue
    /// midiendo lo que medía. Si la mezcla alargara o acortara los trozos, el sonido se
    /// iria desplazando poco a poco y a los dos minutos ya no cuadraria con la imagen.
    #[test]
    #[ignore]
    fn el_sistema_y_el_microfono_a_la_vez_no_cambian_la_duracion() {
        let captura = empezar(
            Fuentes {
                sistema: true,
                microfono: true,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("abrir los dos");
        let formato = captura.formato;
        std::thread::sleep(std::time::Duration::from_millis(600));

        let mut bytes = 0usize;
        let mut con_voz = 0usize;
        let mut ultimo_inicio = 0i64;
        while let Ok(trozo) = captura.trozos.try_recv() {
            // Cada trozo empieza justo donde acababa el anterior: la marca de tiempo se
            // calcula contando bytes, así que si la mezcla cambiara el tamaño, aquí se
            // vería un salto.
            assert_eq!(
                trozo.desde_el_inicio,
                formato.duracion_de(bytes),
                "el trozo mezclado no empieza donde acababa el anterior"
            );
            assert!(trozo.desde_el_inicio >= ultimo_inicio, "el tiempo va hacia atrás");
            // S11 (pistas): la voz va aparte y mide lo mismo que su trozo, o las dos pistas
            // se despegarían al juntarlas al guardar.
            if let Some(voz) = trozo.voz.as_ref() {
                assert_eq!(voz.len(), trozo.datos.len(), "la voz de un trozo no mide lo que el trozo");
                con_voz += 1;
            }
            ultimo_inicio = trozo.desde_el_inicio;
            bytes += trozo.datos.len();
        }
        captura.parar();
        println!(
            "{bytes} bytes del PC, {:.2} s, y {con_voz} trozos con la voz aparte",
            bytes as f64 / (48_000.0 * 8.0)
        );
        assert!(bytes > 0, "no ha llegado sonido de ninguna de las dos fuentes");
    }

    /// S11 (pistas): la voz de un trozo mide SIEMPRE lo que el trozo del maestro, llegue lo
    /// que llegue del microfono. Si midiera otra cosa, la pista de la voz se iria
    /// adelantando o retrasando respecto a la del PC, y al juntarlas al guardar no cuadrarian.
    #[test]
    fn la_voz_de_un_trozo_mide_lo_que_el_trozo() {
        // Llega menos de lo que dura el trozo: lo que falta, en silencio y al final.
        let mut pendiente = vec![0.5, -0.5, 0.25];
        assert_eq!(sacar_voz(&mut pendiente, 5, 100), vec![0.5, -0.5, 0.25, 0.0, 0.0]);
        assert!(pendiente.is_empty(), "lo gastado no se queda para el trozo siguiente");

        // Llega de mas: se gasta lo que dura el trozo y el resto espera al siguiente.
        let mut pendiente = vec![0.1, 0.2, 0.3, 0.4];
        assert_eq!(sacar_voz(&mut pendiente, 3, 100), vec![0.1, 0.2, 0.3]);
        assert_eq!(pendiente, vec![0.4]);

        // Y si se ha ido amontonando por encima del tope, se tira lo mas viejo.
        let mut pendiente = vec![9.0, 9.0, 0.1, 0.2];
        assert_eq!(sacar_voz(&mut pendiente, 2, 2), vec![0.1, 0.2]);
    }

    /// Lo que va a la repeticion instantanea y a la vista previa en vivo sigue siendo la
    /// mezcla de las dos fuentes, como hasta la 0.4.0, y recortada en los topes.
    #[test]
    fn la_mezcla_de_un_trozo_es_la_de_siempre() {
        let bytes = |v: &[f32]| super::super::mezcla::como_bytes(v);
        let solo = Trozo { datos: bytes(&[0.5, -0.5]), voz: None, desde_el_inicio: 0 };
        assert_eq!(&*solo.mezcla(), &solo.datos[..], "sin voz, el trozo tal cual");

        let con_voz = Trozo {
            datos: bytes(&[0.5, -0.5, 0.9]),
            voz: Some(bytes(&[0.25, 0.0, 0.5])),
            desde_el_inicio: 0,
        };
        let mezcla = super::super::mezcla::como_flotantes(&con_voz.mezcla());
        assert_eq!(mezcla, vec![0.75, -0.5, 1.0], "sumadas, y lo que se pasa se queda en el tope");
        // Y el trozo no cambia: las dos pistas siguen enteras para sus archivos.
        assert_eq!(super::super::mezcla::como_flotantes(&con_voz.datos), vec![0.5, -0.5, 0.9]);
    }

    /// La estructura que se le pasa a Windows tiene que ser coherente consigo misma, o el
    /// codificador la rechaza sin decir por que.
    #[test]
    fn el_formato_para_windows_cuadra_consigo_mismo() {
        let formato = Formato {
            canales: 2,
            muestras_por_segundo: 48_000,
            bits_por_muestra: 32,
        };
        let wave = como_waveformat(formato);
        // `WAVEFORMATEX` viene empaquetada, asi que no se puede coger una referencia a sus
        // campos: se copian a variables sueltas antes de compararlos.
        let (canales, bits, alineacion) = (wave.nChannels, wave.wBitsPerSample, wave.nBlockAlign);
        let (por_segundo, muestras) = (wave.nAvgBytesPerSec, wave.nSamplesPerSec);
        assert_eq!(u32::from(alineacion), u32::from(canales) * u32::from(bits) / 8);
        assert_eq!(por_segundo, muestras * u32::from(alineacion));
    }
}

#[cfg(test)]
mod prueba_de_verdad {
    use super::*;

    /// Abre el altavoz de verdad y comprueba que Windows entrega sonido. No corre sola
    /// porque necesita una tarjeta de sonido y medio segundo:
    /// `cargo test --lib escuchar_el_altavoz -- --ignored --nocapture`.
    ///
    /// Con el equipo en silencio tambien pasa, pero NO porque el loopback entregue
    /// silencio: cuando no suena nada no entrega nada, medido el 17 de septiembre de 2026
    /// (esta misma prueba daba cero trozos con el altavoz callado, y su comentario decia lo
    /// contrario). Lo que rellena el silencio es `capturar`, con el reloj de la maquina.
    /// Lo que se comprueba es que el grifo esta abierto, suene algo o no.
    #[test]
    #[ignore]
    fn escuchar_el_altavoz_de_verdad() {
        let captura = empezar(
            Fuentes {
                sistema: true,
                microfono: false,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .expect("no se ha podido abrir el altavoz");
        println!(
            "altavoz: {} canales a {} Hz, {} bits",
            captura.formato.canales,
            captura.formato.muestras_por_segundo,
            captura.formato.bits_por_muestra
        );
        std::thread::sleep(std::time::Duration::from_millis(600));

        let mut bytes = 0usize;
        let mut trozos = 0usize;
        let mut con_sonido = 0usize;
        while let Ok(trozo) = captura.trozos.try_recv() {
            bytes += trozo.datos.len();
            trozos += 1;
            if trozo.datos.iter().any(|b| *b != 0) {
                con_sonido += 1;
            }
        }
        let segundos = captura.formato.duracion_de(bytes) as f64 / 10_000_000.0;
        println!("{trozos} trozos, {bytes} bytes, {segundos:.2} s de sonido, {con_sonido} con algo sonando");
        captura.parar();

        assert!(trozos > 0, "Windows no ha entregado ni un trozo de sonido");
        assert!(
            segundos > 0.3,
            "en 0,6 s deberían llegar más de 0,3 s de sonido y han llegado {segundos:.2}"
        );
    }
}
