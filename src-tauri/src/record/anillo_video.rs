//! El anillo de los ultimos segundos en video (issue #28): trozos H.264 que escribe el
//! codificador de la tarjeta grafica, como el de NVIDIA.
//!
//! El anillo de QOI (`buffer::Anillo`) guarda cada fotograma sin perdida: con un juego o un
//! video delante, 30 s a 1080p y 60 fps pueden ser 3,9 GB. Aqui cada trozo de cinco segundos
//! es un MP4 que empieza en fotograma clave, asi que se puede leer solo y tirar entero, igual
//! que los de QOI. Medido el 21 de diciembre de 2026 (`bench_anillo_video`, y el plan en
//! `_encargos/winshotx/anillo-video/PLAN.md`): de 10 a 160 veces menos disco que QOI y 48-51 dB
//! de PSNR.
//!
//! **La imagen entra como textura de la tarjeta, no como bufer de memoria.** Desde memoria,
//! convertir y subir cada fotograma costaba el 37-49 % de un nucleo a 1080p y 60 fps (mas que
//! el anillo de QOI); desde una textura, el 9-18 %.
//!
//! **Y el control es VBR con techo** (`PeakConstrainedVBR`), no «calidad constante»: con la
//! calidad constante la pantalla quieta gasta aun menos, pero no hay techo, y el techo es lo
//! que Ajustes le ensenna a quien lo enciende (`bytes_max`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use windows::core::{Interface, HSTRING};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Media::MediaFoundation::*;

use crate::error::{AppError, Result};

/// Bits por pixel y fotograma de media. El pico es el doble.
///
/// Con 0,1 la interfaz y el texto salen a 50 dB de PSNR (a simple vista, iguales), y una
/// pantalla que cambia entera se queda en la media: 1080p a 60 son 12,4 Mbps.
const BITS_POR_PIXEL: f64 = 0.1;
/// La media nunca baja de esto (una ventana pequenna a 15 fps se veria borrosa)...
const MEDIA_MINIMA: f64 = 2_000_000.0;
/// ...ni el pico pasa de esto, que es lo que aguantan los codificadores de las tarjetas en H.264.
const PICO_MAXIMO: f64 = 60_000_000.0;

/// La media y el pico, en bits por segundo, para grabar asi.
pub fn bitrate(ancho: u32, alto: u32, fps: u32) -> (u32, u32) {
    let media = (f64::from(ancho) * f64::from(alto) * f64::from(fps.max(1)) * BITS_POR_PIXEL)
        .clamp(MEDIA_MINIMA, PICO_MAXIMO / 2.0);
    (media as u32, (media * 2.0) as u32)
}

/// Lo que puede llegar a ocupar el anillo en video: el pico por los segundos, mas el trozo
/// que se esta escribiendo (que se cuenta entero). Es el techo de verdad: el modo de control
/// no deja pasar del pico.
pub fn bytes_max(segundos: u32, fps: u32, ancho: u32, alto: u32) -> u64 {
    let (_, pico) = bitrate(ancho, alto, fps);
    let segundos = u64::from(segundos) + super::buffer::SEGMENTO_MS / 1000;
    u64::from(pico) / 8 * segundos
}

fn empaquetar(alto: u32, bajo: u32) -> u64 {
    (u64::from(alto) << 32) | u64::from(bajo)
}

fn atributos(cuantos: u32) -> Result<IMFAttributes> {
    let mut atributos = None;
    unsafe { MFCreateAttributes(&mut atributos, cuantos) }?;
    atributos.ok_or_else(|| AppError::Msg("Media Foundation no ha dado atributos".into()))
}

/// La tarjeta grafica con la que trabaja el codificador: su dispositivo D3D11 y el gestor
/// que se lo presta a Media Foundation.
pub struct Tarjeta {
    pub dispositivo: ID3D11Device,
    pub contexto: ID3D11DeviceContext,
    gestor: IMFDXGIDeviceManager,
}

impl Tarjeta {
    /// Un dispositivo nuevo, con soporte de video (sin el, el codificador no lo acepta).
    pub fn nueva() -> Result<Self> {
        let mut dispositivo = None;
        let mut contexto = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dispositivo),
                None,
                Some(&mut contexto),
            )?;
        }
        let dispositivo: ID3D11Device =
            dispositivo.ok_or_else(|| AppError::Msg("la tarjeta grafica no ha dado dispositivo".into()))?;
        let contexto = contexto.ok_or_else(|| AppError::Msg("la tarjeta grafica no ha dado contexto".into()))?;
        Self::con(dispositivo, contexto)
    }

    /// La de un dispositivo que ya existe: el de la captura, para que la textura que da
    /// Windows se copie al codificador sin salir de el.
    pub fn de(dispositivo: &ID3D11Device) -> Result<Self> {
        let contexto = unsafe { dispositivo.GetImmediateContext() }?;
        Self::con(dispositivo.clone(), contexto)
    }

    fn con(dispositivo: ID3D11Device, contexto: ID3D11DeviceContext) -> Result<Self> {
        // El codificador lo usa desde sus hilos: sin esto, se pisan con los nuestros.
        let multi: ID3D11Multithread = dispositivo.cast()?;
        unsafe {
            let _ = multi.SetMultithreadProtected(true);
        }
        let mut token = 0u32;
        let mut gestor = None;
        unsafe { MFCreateDXGIDeviceManager(&mut token, &mut gestor) }?;
        let gestor = gestor.ok_or_else(|| AppError::Msg("Media Foundation no ha dado el gestor de la tarjeta".into()))?;
        unsafe { gestor.ResetDevice(&dispositivo, token) }?;
        Ok(Self { dispositivo, contexto, gestor })
    }
}

// SAFETY: el dispositivo es de hilos libres y su contexto lleva la proteccion de hilos puesta
// (`con`); el gestor de Media Foundation tambien es de hilos libres.
unsafe impl Send for Tarjeta {}
unsafe impl Sync for Tarjeta {}

/// Las texturas en las que la captura deja cada fotograma para el codificador, ya metidas en
/// muestras de Media Foundation.
///
/// **Por que un asignador y no una textura fija:** el codificador lee la textura por su
/// cuenta, despues de `WriteSample`, y si la captura la volviera a llenar antes con el
/// fotograma siguiente se grabaria ese dos veces. Las muestras del asignador vuelven solas a
/// la piscina cuando el codificador las suelta; si no queda ninguna libre, la captura se
/// salta ese fotograma en vez de pisar uno que aun no se ha leido.
pub struct Piscina {
    asignador: IMFVideoSampleAllocatorEx,
    pub ancho: u32,
    pub alto: u32,
}

// SAFETY: el asignador de Media Foundation es de hilos libres.
unsafe impl Send for Piscina {}

/// Una muestra de la piscina con el fotograma ya copiado, camino del codificador.
pub struct Muestra(pub IMFSample);

// SAFETY: como el `Trozo`: es de hilos libres y solo la usa un hilo cada vez.
unsafe impl Send for Muestra {}

/// Lo que manda la captura al anillo en video en vez de los pixeles: la muestra con el
/// fotograma (ya en la tarjeta, con su `Flush` hecho) y la tarjeta en la que esta.
pub struct FotogramaDeVideo {
    pub muestra: Muestra,
    pub tarjeta: Arc<Tarjeta>,
}

/// El interruptor del video entre la captura y el anillo. Puesto, el anillo ha dejado el
/// video (no abre el codificador, no es de la tarjeta o ha fallado) y la captura vuelve a leer
/// los pixeles a la CPU, como antes, empezando por un fotograma entero.
#[derive(Clone, Default)]
pub struct SinVideo(Arc<std::sync::atomic::AtomicBool>);

impl SinVideo {
    pub fn poner(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn puesto(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Piscina {
    /// Cuantas texturas como mucho. El procesador de video que pasa el BGRA a NV12 las suelta
    /// en cuanto lo ha hecho, asi que casi nunca hay mas de dos fuera.
    const MAXIMO: u32 = 6;

    pub fn nueva(tarjeta: &Tarjeta, ancho: u32, alto: u32) -> Result<Self> {
        let asignador: IMFVideoSampleAllocatorEx = unsafe {
            let mut crudo = std::ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut crudo)?;
            IMFVideoSampleAllocatorEx::from_raw(crudo)
        };
        let ajustes = atributos(2)?;
        unsafe {
            asignador.SetDirectXManager(&tarjeta.gestor)?;
            ajustes.SetUINT32(
                &MF_SA_D3D11_BINDFLAGS,
                (windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0
                    | windows::Win32::Graphics::Direct3D11::D3D11_BIND_SHADER_RESOURCE.0) as u32,
            )?;
            // ARGB32 y no RGB32: asi la textura sale en B8G8R8A8, el formato de la captura, y se
            // puede copiar de una a otra (`CopyResource` no copia entre B8G8R8A8 y B8G8R8X8).
            let tipo = tipo_sin_comprimir(&MFVideoFormat_ARGB32, (ancho, alto), 30)?;
            asignador.InitializeSampleAllocatorEx(2, Self::MAXIMO, &ajustes, &tipo)?;
        }
        Ok(Self { asignador, ancho, alto })
    }

    /// Una muestra libre y su textura, o `None` si estan todas en el codificador.
    pub fn coger(&self) -> Result<Option<(Muestra, ID3D11Texture2D)>> {
        let muestra = match unsafe { self.asignador.AllocateSample() } {
            Ok(muestra) => muestra,
            Err(error) if error.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let textura: ID3D11Texture2D = unsafe {
            let dxgi: IMFDXGIBuffer = muestra.GetBufferByIndex(0)?.cast()?;
            let mut crudo = std::ptr::null_mut();
            dxgi.GetResource(&ID3D11Texture2D::IID, &mut crudo)?;
            ID3D11Texture2D::from_raw(crudo)
        };
        Ok(Some((Muestra(muestra), textura)))
    }
}

/// Un trozo del anillo: un MP4 que se esta escribiendo, con los instantes de lo que lleva.
pub struct Trozo {
    escritor: IMFSinkWriter,
    flujo: u32,
    /// Lo que dura un fotograma, en unidades de 100 ns.
    dura: i64,
    /// El instante del anillo del primer fotograma, en ms: el cero de sus marcas de tiempo.
    /// `None` hasta que se escribe el primero (se abre por adelantado, ver `Taller`).
    pub desde_ms: Option<u64>,
    /// El instante del anillo de cada fotograma escrito, en orden. Es el que vale al
    /// rescatar: el MP4 los encaja en la rejilla de su ritmo y los mueve hasta medio fotograma.
    pub tiempos: Vec<u64>,
}

// SAFETY: el escritor de Media Foundation es de hilos libres (se crea en un hilo MTA) y el
// `Trozo` lo usa un solo hilo cada vez: se abre en uno, se escribe en otro y se cierra en un
// tercero, nunca a la vez.
unsafe impl Send for Trozo {}

/// Un tipo de video sin comprimir de esa medida y ese ritmo.
fn tipo_sin_comprimir(subtipo: &windows::core::GUID, (ancho, alto): (u32, u32), fps: u32) -> Result<IMFMediaType> {
    let tipo = unsafe { MFCreateMediaType() }?;
    unsafe {
        tipo.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        tipo.SetGUID(&MF_MT_SUBTYPE, subtipo)?;
        tipo.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        tipo.SetUINT64(&MF_MT_FRAME_SIZE, empaquetar(ancho, alto))?;
        tipo.SetUINT64(&MF_MT_FRAME_RATE, empaquetar(fps.max(1), 1))?;
        tipo.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, empaquetar(1, 1))?;
    }
    Ok(tipo)
}

impl Trozo {
    /// Abre `ruta` para escribir en H.264, a la medida `salida`, texturas BGRA de la medida
    /// `entrada` de la `tarjeta`. Si las dos medidas no son iguales, encoge el procesador de
    /// video que pone el escritor entre medias, en la tarjeta. El primer fotograma que se
    /// escriba sera clave, y el unico del trozo.
    ///
    /// **Un solo fotograma clave por trozo:** sin pedirlo, el codificador mete uno cada poco, y
    /// cada uno es una imagen entera. Con el escritorio quieto y solo el raton moviendose, eso
    /// era casi todo lo que se escribia. Un trozo siempre se lee desde el principio, asi que no
    /// necesita mas que el primero. Si un codificador no acepta el ajuste, se abre sin el.
    pub fn abrir(ruta: &Path, entrada: (u32, u32), salida: (u32, u32), fps: u32, tarjeta: &Tarjeta) -> Result<Self> {
        Self::abrir_con(ruta, entrada, salida, fps, tarjeta, true).or_else(|error| {
            eprintln!("[replay] el codificador no acepta un solo fotograma clave por trozo, se abre sin eso: {error}");
            let _ = std::fs::remove_file(ruta);
            Self::abrir_con(ruta, entrada, salida, fps, tarjeta, false)
        })
    }

    fn abrir_con(
        ruta: &Path,
        entrada: (u32, u32),
        salida: (u32, u32),
        fps: u32,
        tarjeta: &Tarjeta,
        un_clave: bool,
    ) -> Result<Self> {
        let fps = fps.max(1);
        let ajustes = atributos(3)?;
        unsafe {
            ajustes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            ajustes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            ajustes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &tarjeta.gestor)?;
        }
        let escritor = unsafe { MFCreateSinkWriterFromURL(&HSTRING::from(ruta.as_os_str()), None, &ajustes) }?;

        let (media, pico) = bitrate(salida.0, salida.1, fps);
        let comprimido = tipo_sin_comprimir(&MFVideoFormat_H264, salida, fps)?;
        unsafe { comprimido.SetUINT32(&MF_MT_AVG_BITRATE, media) }?;
        let flujo = unsafe { escritor.AddStream(&comprimido) }?;

        let entrada = tipo_sin_comprimir(&MFVideoFormat_RGB32, entrada, fps)?;
        let control = atributos(4)?;
        unsafe {
            control.SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
            )?;
            control.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, media)?;
            control.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, pico)?;
            if un_clave {
                // Cabe el trozo entero (cinco segundos) y uno de sobra.
                let segundos = (super::buffer::SEGMENTO_MS / 1000) as u32 + 1;
                control.SetUINT32(&CODECAPI_AVEncMPVGOPSize, fps * segundos)?;
            }
            escritor.SetInputMediaType(flujo, &entrada, &control)?;
            escritor.BeginWriting()?;
        }
        Ok(Self { escritor, flujo, dura: 10_000_000 / i64::from(fps), desde_ms: None, tiempos: Vec::new() })
    }

    /// Escribe la textura tal como esta en la tarjeta, en el instante `ts_ms` del anillo.
    ///
    /// **Quien la haya llenado tiene que haber hecho `Flush` del contexto antes**: el
    /// codificador la lee por su cuenta, y sin eso lee lo de antes de la copia (medido: graba
    /// negro, `la_textura_llega_al_codificador` del banco).
    pub fn escribir(&mut self, textura: &ID3D11Texture2D, ts_ms: u64) -> Result<()> {
        let muestra = unsafe {
            let bufer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, textura, 0, false)?;
            let muestra = MFCreateSample()?;
            muestra.AddBuffer(&bufer)?;
            muestra
        };
        self.escribir_muestra(&muestra, ts_ms)
    }

    /// Escribe una muestra que ya lleva su textura (la de la `Piscina`), en el instante
    /// `ts_ms` del anillo. Lo mismo que `escribir`: el `Flush`, antes.
    pub fn escribir_muestra(&mut self, muestra: &IMFSample, ts_ms: u64) -> Result<()> {
        let desde = *self.desde_ms.get_or_insert(ts_ms);
        unsafe {
            let bufer = muestra.GetBufferByIndex(0)?;
            let plano: IMF2DBuffer = bufer.cast()?;
            bufer.SetCurrentLength(plano.GetContiguousLength()?)?;
            muestra.SetSampleTime(ts_ms.saturating_sub(desde) as i64 * 10_000)?;
            muestra.SetSampleDuration(self.dura)?;
            self.escritor.WriteSample(self.flujo, muestra)?;
        }
        self.tiempos.push(ts_ms);
        Ok(())
    }

    /// Que codificador ha cogido el escritor y si es de la tarjeta: para el log, y para que
    /// las pruebas vean que no se ha caido al de Windows por CPU sin decir nada.
    pub fn codificador(&self) -> Option<(String, bool)> {
        let ex: IMFSinkWriterEx = self.escritor.cast().ok()?;
        for i in 0..8 {
            let mut categoria = windows::core::GUID::zeroed();
            let mut transformada = None;
            unsafe { ex.GetTransformForStream(self.flujo, i, Some(&mut categoria), &mut transformada) }.ok()?;
            if categoria != MFT_CATEGORY_VIDEO_ENCODER {
                continue;
            }
            let atributos = unsafe { transformada?.GetAttributes() }.ok()?;
            let texto = |clave: &windows::core::GUID| -> Option<String> {
                let mut largo = 0u32;
                let mut texto = windows::core::PWSTR::null();
                unsafe { atributos.GetAllocatedString(clave, &mut texto, &mut largo) }.ok()?;
                let leido = unsafe { texto.to_string() }.ok();
                unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(texto.0 as *const _)) };
                leido
            };
            // El de la tarjeta de este portatil no trae nombre (medido el 21-dic), pero los de
            // las tarjetas traen siempre su direccion: se dice lo que haya.
            let direccion = texto(&MFT_ENUM_HARDWARE_URL_Attribute);
            let por_tarjeta = direccion.is_some();
            let nombre = texto(&MFT_FRIENDLY_NAME_Attribute).or(direccion).unwrap_or_else(|| "el de Windows".into());
            return Some((nombre, por_tarjeta));
        }
        None
    }

    /// Cierra el MP4 (sin esto no tiene indice y no lo abre nadie) y devuelve sus instantes.
    pub fn cerrar(self) -> Result<Vec<u64>> {
        unsafe { self.escritor.Finalize() }?;
        Ok(self.tiempos)
    }
}

/// Un trozo ya cerrado: su MP4 y el instante del anillo de cada fotograma, en orden.
#[derive(Debug, Clone)]
pub struct TrozoCerrado {
    pub ruta: PathBuf,
    pub tiempos: Vec<u64>,
}

/// Media Foundation para el anillo en video: encendido una vez para todo el proceso y nunca
/// apagado, y COM de hilos libres en este hilo mientras viva.
///
/// **Trampa medida (21-dic-2026): Media Foundation no se apaga del todo y se vuelve a encender
/// con el codificador de la tarjeta de por medio.** Con un `MFShutdown` por hilo, al acabar el
/// ultimo se apagaba entero, y al volver a codificar en el mismo proceso revento con un acceso
/// indebido a memoria (`0xc0000005`), sin error antes: el banco caia en la segunda vuelta, y en
/// la app habria caido al apagar y volver a encender el anillo. Las pruebas no lo veian porque
/// encendian Media Foundation sin apagarlo nunca. Lo mismo con el MTA de COM: se mantiene vivo
/// (`CoIncrementMTAUsage`) aunque acabe el hilo que lo encendio, porque la captura suelta sus
/// texturas del codificador cuando Windows quiere, en sus propios hilos.
pub struct MfEnHilo {
    com: bool,
}

fn encender_media_foundation() {
    static HECHO: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    HECHO.get_or_init(|| unsafe {
        // La galleta no se devuelve nunca: el MTA vive lo que el proceso.
        let _ = windows::Win32::System::Com::CoIncrementMTAUsage();
        if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            eprintln!("[replay] Media Foundation no ha arrancado: {error}");
        }
    });
}

impl MfEnHilo {
    pub fn nuevo() -> Self {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        encender_media_foundation();
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self { com }
    }
}

impl Drop for MfEnHilo {
    fn drop(&mut self) {
        if self.com {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// Si este equipo tiene un codificador H.264 en la tarjeta grafica. Sin el, el anillo se queda
/// en QOI: el de Windows por CPU gastaria mucho mas que QOI (medido en el banco: del 24 al 253 %
/// de un nucleo). Se mira una vez, en otro hilo (COM se enciende alli y no en el de quien llama).
pub fn hay_codificador() -> bool {
    static HAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAY.get_or_init(|| {
        std::thread::spawn(|| {
            let _mf = MfEnHilo::nuevo();
            let salida = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
            let mut activos: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut cuantos = 0u32;
            let hecho = unsafe {
                MFTEnumEx(
                    MFT_CATEGORY_VIDEO_ENCODER,
                    MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
                    None,
                    Some(&salida),
                    &mut activos,
                    &mut cuantos,
                )
            };
            if !activos.is_null() {
                // SAFETY: Media Foundation deja `cuantos` interfaces seguidas; se sueltan y se
                // libera la lista.
                unsafe {
                    for activo in std::slice::from_raw_parts_mut(activos, cuantos as usize) {
                        activo.take();
                    }
                    windows::Win32::System::Com::CoTaskMemFree(Some(activos as *const _));
                }
            }
            hecho.is_ok() && cuantos > 0
        })
        .join()
        .unwrap_or(false)
    })
}

/// Se pone cuando un trozo termina de cerrarse. Hasta entonces su MP4 no tiene indice: no se
/// puede leer, y en Windows tampoco borrar (el escritor lo tiene abierto).
#[derive(Clone, Default)]
pub struct Cerrado(Arc<(parking_lot::Mutex<Option<bool>>, parking_lot::Condvar)>);

impl Cerrado {
    fn marcar(&self, bien: bool) {
        let (hecho, aviso) = &*self.0;
        *hecho.lock() = Some(bien);
        aviso.notify_all();
    }

    /// Espera a que se cierre. Devuelve si salio bien.
    pub fn esperar(&self) -> bool {
        let (hecho, aviso) = &*self.0;
        let mut hecho = hecho.lock();
        loop {
            if let Some(bien) = *hecho {
                return bien;
            }
            aviso.wait(&mut hecho);
        }
    }

    fn listo(&self) -> bool {
        self.0 .0.lock().is_some()
    }
}

/// Un trozo de la lista del anillo: cerrado, o cerrandose en otro hilo.
struct Pieza {
    ruta: PathBuf,
    tiempos: Vec<u64>,
    cerrado: Cerrado,
}

/// Lo que se lleva un rescate: cada trozo de la ventana con su aviso de cerrado (el ultimo
/// suele estar cerrandose todavia cuando se pulsa la tecla).
pub type TrozosDelRescate = Vec<(TrozoCerrado, Cerrado)>;

/// El anillo en video: los trozos vivos, el que se esta escribiendo y el siguiente, que se
/// abre por adelantado.
///
/// Es el mismo anillo que `buffer::Anillo` (trozos de cinco segundos, se tira el de delante
/// cuando el siguiente ya empieza antes del corte, y nada se borra mientras un rescate lo esta
/// leyendo), con dos diferencias que vienen del escritor de Media Foundation:
///
/// - **Abrir un trozo cuesta de 160 a 260 ms y cerrarlo de 35 a 55** (medido en el banco). En
///   el hilo del anillo serian fotogramas amontonados cada cinco segundos, asi que el siguiente
///   se abre en otro hilo mientras se escribe el de ahora, y el que se acaba se cierra en otro.
/// - **Un trozo no se puede leer hasta que se cierra** (el MP4 lleva el indice al final): cada
///   uno lleva su `Cerrado`, y el rescate lo espera antes de leerlo.
pub struct AnilloVideo {
    dir: PathBuf,
    ventana_ms: u64,
    fps: u32,
    entrada: (u32, u32),
    salida: (u32, u32),
    piezas: std::collections::VecDeque<Pieza>,
    /// El que se esta escribiendo, su archivo y la tarjeta con la que se abrio.
    actual: Option<(Trozo, PathBuf, Arc<Tarjeta>)>,
    /// El siguiente, abriendose en otro hilo.
    siguiente: Option<(std::sync::mpsc::Receiver<Result<Trozo>>, PathBuf, Arc<Tarjeta>)>,
    numero: u32,
    /// Trozos que ya no caben pero que no se pueden borrar todavia: un rescate los esta leyendo
    /// o aun se estan cerrando.
    por_borrar: Vec<(PathBuf, Cerrado)>,
    copiando: Arc<AtomicUsize>,
    bytes_max: u64,
    bytes_cerrados: u64,
    bytes_actual: u64,
    escritos_cerrados: u64,
    medido: Option<std::time::Instant>,
}

fn tamanno(ruta: &Path) -> u64 {
    std::fs::metadata(ruta).map_or(0, |datos| datos.len())
}

impl AnilloVideo {
    /// Un anillo vacio en `dir`, para imagenes de la medida `entrada` guardadas a la medida
    /// `salida`. El primer trozo se abre con el primer fotograma, que es cuando se sabe la
    /// tarjeta de la captura.
    pub fn nuevo(dir: &Path, ventana_ms: u64, fps: u32, entrada: (u32, u32), salida: (u32, u32)) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            ventana_ms,
            fps,
            entrada,
            salida,
            piezas: std::collections::VecDeque::new(),
            actual: None,
            siguiente: None,
            numero: 0,
            por_borrar: Vec::new(),
            copiando: Arc::new(AtomicUsize::new(0)),
            bytes_max: bytes_max((ventana_ms / 1000) as u32, fps, salida.0, salida.1),
            bytes_cerrados: 0,
            bytes_actual: 0,
            escritos_cerrados: 0,
            medido: None,
        })
    }

    fn ruta(&mut self) -> PathBuf {
        self.numero += 1;
        self.dir.join(format!("trozo-{}.mp4", self.numero))
    }

    /// Abre el siguiente en otro hilo.
    fn preparar(&mut self, tarjeta: &Arc<Tarjeta>) {
        let ruta = self.ruta();
        let (dar, recibir) = std::sync::mpsc::channel();
        let (donde, suya, entrada, salida, fps) = (ruta.clone(), tarjeta.clone(), self.entrada, self.salida, self.fps);
        std::thread::spawn(move || {
            let _mf = MfEnHilo::nuevo();
            let _ = dar.send(Trozo::abrir(&donde, entrada, salida, fps, &suya));
        });
        self.siguiente = Some((recibir, ruta, tarjeta.clone()));
    }

    /// Pone a escribir el que se preparo (o uno abierto aqui mismo si no lo hay, o era de otra
    /// tarjeta) y prepara el siguiente.
    fn estrenar(&mut self, tarjeta: &Arc<Tarjeta>) -> Result<()> {
        let preparado = match self.siguiente.take() {
            Some((recibir, ruta, suya)) if Arc::ptr_eq(&suya, tarjeta) => match recibir.recv() {
                Ok(Ok(trozo)) => Some((trozo, ruta)),
                Ok(Err(error)) => {
                    let _ = std::fs::remove_file(&ruta);
                    return Err(error);
                }
                Err(_) => None,
            },
            Some((recibir, ruta, _)) => {
                // De una tarjeta que ya no es la de la captura: se tira cuando acabe de abrirse.
                std::thread::spawn(move || {
                    drop(recibir.recv());
                    let _ = std::fs::remove_file(ruta);
                });
                None
            }
            None => None,
        };
        let (trozo, ruta) = match preparado {
            Some(par) => par,
            None => {
                let ruta = self.ruta();
                (Trozo::abrir(&ruta, self.entrada, self.salida, self.fps, tarjeta)?, ruta)
            }
        };
        self.actual = Some((trozo, ruta, tarjeta.clone()));
        self.medido = None;
        self.preparar(tarjeta);
        Ok(())
    }

    /// Que codificador lleva el trozo de ahora y si es de la tarjeta. `None` antes del primero.
    pub fn codificador(&self) -> Option<(String, bool)> {
        self.actual.as_ref().and_then(|(trozo, ..)| trozo.codificador())
    }

    /// Escribe un fotograma de la captura (`muestra`, ya con su `Flush`). Cambia de trozo cada
    /// `SEGMENTO_MS`, o si la captura ha cambiado de tarjeta, y tira lo que ya no cabe.
    pub fn escribir(&mut self, muestra: &Muestra, tarjeta: &Arc<Tarjeta>, ts_ms: u64) -> Result<()> {
        let rotar = match &self.actual {
            None => true,
            Some((trozo, _, suya)) => {
                !Arc::ptr_eq(suya, tarjeta)
                    || trozo.desde_ms.is_some_and(|desde| ts_ms.saturating_sub(desde) >= super::buffer::SEGMENTO_MS)
            }
        };
        if rotar {
            self.cerrar_actual();
            self.podar(ts_ms);
            self.estrenar(tarjeta)?;
        }
        let (trozo, ruta, _) = self.actual.as_mut().ok_or_else(|| AppError::Msg("el anillo esta cerrado".into()))?;
        trozo.escribir_muestra(&muestra.0, ts_ms)?;
        // Lo que ocupa el de ahora se mira en disco, y como mucho dos veces por segundo.
        if self.medido.is_none_or(|cuando| cuando.elapsed().as_millis() >= 500) {
            self.bytes_actual = tamanno(ruta);
            self.medido = Some(std::time::Instant::now());
        }
        Ok(())
    }

    /// Cierra en otro hilo el trozo de ahora; el siguiente fotograma estrena el preparado.
    fn cerrar_actual(&mut self) {
        let Some((trozo, ruta, _)) = self.actual.take() else {
            return;
        };
        self.escritos_cerrados += self.bytes_actual;
        self.bytes_actual = 0;
        if trozo.tiempos.is_empty() {
            // Nada escrito: no entra en la lista.
            std::thread::spawn(move || {
                let _mf = MfEnHilo::nuevo();
                drop(trozo);
                let _ = std::fs::remove_file(ruta);
            });
            return;
        }
        let cerrado = Cerrado::default();
        self.piezas.push_back(Pieza { ruta: ruta.clone(), tiempos: trozo.tiempos.clone(), cerrado: cerrado.clone() });
        std::thread::spawn(move || {
            let _mf = MfEnHilo::nuevo();
            let bien = match trozo.cerrar() {
                Ok(_) => true,
                Err(error) => {
                    eprintln!("[replay] no se ha podido cerrar {}: {error}", ruta.display());
                    false
                }
            };
            cerrado.marcar(bien);
        });
    }

    /// Tira los trozos que se salen de la ventana (o del tope de disco), igual que el de QOI:
    /// se conserva el que contiene el corte.
    fn podar(&mut self, ahora_ms: u64) {
        let corte = ahora_ms.saturating_sub(self.ventana_ms);
        self.bytes_cerrados = self.piezas.iter().map(|pieza| tamanno(&pieza.ruta)).sum();
        while self.piezas.len() >= 2 && (self.piezas[1].tiempos[0] <= corte || self.bytes() > self.bytes_max) {
            if let Some(vieja) = self.piezas.pop_front() {
                self.bytes_cerrados = self.bytes_cerrados.saturating_sub(tamanno(&vieja.ruta));
                self.por_borrar.push((vieja.ruta, vieja.cerrado));
            }
        }
        if self.copiando.load(Ordering::Acquire) == 0 {
            // Uno que aun se esta cerrando se queda para la siguiente vez.
            self.por_borrar.retain(|(ruta, cerrado)| !cerrado.listo() || std::fs::remove_file(ruta).is_err() && ruta.exists());
        }
    }

    /// Lo que hay ahora en la ventana, para rescatarlo en otro hilo: los trozos (el de ahora
    /// pasa a cerrarse), el momento por el que cortar y el guardian que impide borrarlos.
    pub fn instantanea(&mut self, ahora_ms: u64) -> Result<(TrozosDelRescate, u64, super::buffer::Copia)> {
        self.cerrar_actual();
        if self.piezas.is_empty() {
            return Err(AppError::Msg("todavía no hay nada que guardar".into()));
        }
        let copia = super::buffer::Copia::nueva(&self.copiando);
        let corte = ahora_ms.saturating_sub(self.ventana_ms);
        let trozos = self
            .piezas
            .iter()
            .map(|pieza| (TrozoCerrado { ruta: pieza.ruta.clone(), tiempos: pieza.tiempos.clone() }, pieza.cerrado.clone()))
            .collect();
        self.podar(ahora_ms);
        Ok((trozos, corte, copia))
    }

    /// Lo que ocupa en disco lo que hay guardado.
    pub fn bytes(&self) -> u64 {
        self.bytes_cerrados + self.bytes_actual
    }

    /// Todo lo escrito desde que se abrio, sin restar lo tirado.
    pub fn escritos(&self) -> u64 {
        self.escritos_cerrados + self.bytes_actual
    }

    /// Cuantos milisegundos hay guardados de verdad (ver `buffer::Anillo::guardado_ms`).
    pub fn guardado_ms(&self, ahora_ms: u64) -> u64 {
        let desde = self
            .piezas
            .front()
            .and_then(|pieza| pieza.tiempos.first().copied())
            .or_else(|| self.actual.as_ref().and_then(|(trozo, ..)| trozo.desde_ms))
            .unwrap_or(ahora_ms);
        ahora_ms.saturating_sub(desde).min(self.ventana_ms)
    }

    /// Cierra el anillo y borra todo lo que dejo en disco, esperando a los hilos que aun
    /// tengan un trozo abierto (en Windows no se borra un archivo abierto).
    pub fn limpiar(mut self) {
        self.actual = None;
        if let Some((recibir, ..)) = self.siguiente.take() {
            drop(recibir.recv());
        }
        for pieza in &self.piezas {
            pieza.cerrado.esperar();
        }
        for (_, cerrado) in &self.por_borrar {
            cerrado.esperar();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Lo rescatado en video, ya listo para `buffer::ensamblar`: espera a que cada trozo acabe de
/// cerrarse, deja fuera los que no se cerraron bien y pasa el resto a QOI (`a_qoi`).
pub fn rescatar(trozos: TrozosDelRescate, dir: &Path, fps: u32) -> Result<Vec<super::buffer::Segmento>> {
    let buenos: Vec<TrozoCerrado> = trozos
        .into_iter()
        .filter_map(|(trozo, cerrado)| cerrado.esperar().then_some(trozo))
        .collect();
    if buenos.is_empty() {
        return Err(AppError::Msg("todavía no hay nada que guardar".into()));
    }
    a_qoi(&buenos, dir, fps)
}

/// Lo rescatado, en el formato de siempre: cada trozo de video se lee y se guarda en QOI (un
/// `FrameCache` en `dir`, con sus enteros y sus zonas), y lo que sale se cose con
/// `buffer::ensamblar` igual que si viniera del anillo de QOI. Asi el editor, la vista
/// previa, la tira y exportar no saben que hubo video por medio.
///
/// **Los trozos se leen a la vez, uno por hilo**: cada uno empieza en fotograma clave y no
/// necesita a los demas. Medido (`bench_anillo_video`, `rescatar`): 10 s a 1080p y 60 fps,
/// de 2,9-6,3 s uno detras de otro a 1,9-3,3 s a la vez con dos trozos.
///
/// Los instantes salen de `tiempos` y no del MP4, que los encaja en la rejilla de su ritmo.
/// Si el MP4 diera mas fotogramas que instantes, los de mas se tiran.
pub fn a_qoi(trozos: &[TrozoCerrado], dir: &Path, fps: u32) -> Result<Vec<super::buffer::Segmento>> {
    std::fs::create_dir_all(dir)?;
    let paso = 1000 / u64::from(fps.max(1));
    let uno = |(i, trozo): (usize, &TrozoCerrado)| -> Result<super::buffer::Segmento> {
        let ruta = dir.join(format!("rescate-{i}.bin"));
        let mut cache = super::FrameCache::en_archivo(&ruta)?;
        let mut lector = crate::encode::fondo_video::abrir(&trozo.ruta)?;
        let mut tiempos = trozo.tiempos.iter();
        while let Some(cuadro) = lector.siguiente()? {
            let Some(&ts) = tiempos.next() else { break };
            let (ancho, alto) = cuadro.imagen.dimensions();
            cache.push_rgba(cuadro.imagen.as_raw(), ancho, alto, ts)?;
        }
        // Lo que dura cada uno se vuelve a contar al coser; aqui basta con que el ultimo
        // acabe un fotograma despues de empezar.
        let fin = trozo.tiempos.last().map_or(0, |ts| ts + paso);
        Ok(super::buffer::Segmento { ruta, frames: cache.finish(fin, fps)? })
    };
    let hechos: Vec<Result<super::buffer::Segmento>> = std::thread::scope(|s| {
        let uno = &uno;
        let hilos: Vec<_> = trozos.iter().enumerate().map(|par| s.spawn(move || uno(par))).collect();
        hilos
            .into_iter()
            .map(|hilo| hilo.join().unwrap_or_else(|_| Err(AppError::Msg("un trozo del anillo no se ha podido leer".into()))))
            .collect()
    });
    let segmentos: Vec<_> = hechos.into_iter().collect::<Result<_>>()?;
    Ok(segmentos.into_iter().filter(|s| !s.frames.is_empty()).collect())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

    #[test]
    fn el_techo_es_el_pico_por_los_segundos_mas_un_trozo() {
        // 1080p a 60: 12,4 Mbps de media y 24,9 de pico; 30 s + 5 del trozo abierto.
        let (media, pico) = bitrate(1920, 1080, 60);
        assert_eq!((media, pico), (12_441_600, 24_883_200));
        assert_eq!(bytes_max(30, 60, 1920, 1080), 24_883_200 / 8 * 35);
        // 109 MB, frente a los 3,9 GB de QOI con lo mismo.
        assert!(bytes_max(30, 60, 1920, 1080) < 110 * 1_000_000);
        // Una ventana diminuta no baja de la media minima, y el 4K a 60 no pasa del pico maximo.
        assert_eq!(bitrate(320, 240, 15).0, 2_000_000);
        assert_eq!(bitrate(3840, 2160, 60).1, 60_000_000);
    }

    /// Una textura de la tarjeta, mitad de arriba roja y mitad de abajo azul, se escribe y se
    /// lee de vuelta: los colores en su sitio (ni negro ni del reves) y un fotograma por cada
    /// uno escrito, con su instante. Usa el codificador de verdad (el de la tarjeta, o el de
    /// Windows por CPU si no hay) pero no abre nada en pantalla.
    /// Una textura BGRA de un solo color, o mitad y mitad si se dan dos.
    fn textura(tarjeta: &Tarjeta, ancho: u32, alto: u32, arriba: [u8; 4], abajo: [u8; 4]) -> ID3D11Texture2D {
        let mut bgra = vec![0u8; (ancho * alto * 4) as usize];
        for (y, fila) in bgra.chunks_exact_mut(ancho as usize * 4).enumerate() {
            for p in fila.chunks_exact_mut(4) {
                p.copy_from_slice(if y < alto as usize / 2 { &arriba } else { &abajo });
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ancho,
            Height: alto,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let inicial = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr().cast(), SysMemPitch: ancho * 4, SysMemSlicePitch: 0 };
        let mut textura = None;
        unsafe { tarjeta.dispositivo.CreateTexture2D(&desc, Some(&inicial), Some(&mut textura)) }.unwrap();
        textura.unwrap()
    }

    /// Como en la app: Media Foundation una vez para todo el proceso (`MfEnHilo`), y COM de
    /// hilos libres en el hilo de la prueba.
    fn encender() {
        std::mem::forget(MfEnHilo::nuevo());
    }

    /// Dos trozos de video (cinco segundos rojos y cinco verdes, a 10 fps) se rescatan como lo
    /// de siempre: pasados a QOI y cosidos con `ensamblar` desde el corte, se vuelven a dibujar
    /// con el color de cada instante, y lo guardado dura justo desde el corte hasta ahora.
    #[test]
    fn lo_rescatado_en_video_se_cose_como_siempre() {
        use crate::capture::Rect;
        use crate::record::SessionData;

        encender();
        let (ancho, alto) = (320u32, 192u32);
        let tarjeta = Tarjeta::nueva().unwrap();
        let rojo = textura(&tarjeta, ancho, alto, [0, 0, 255, 255], [0, 0, 255, 255]);
        let verde = textura(&tarjeta, ancho, alto, [0, 255, 0, 255], [0, 255, 0, 255]);
        let dir = std::env::temp_dir().join(format!("winshotx-rescate-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut trozos = Vec::new();
        for (n, color) in [&rojo, &verde].into_iter().enumerate() {
            let desde = n as u64 * 5_000;
            let ruta = dir.join(format!("trozo-{n}.mp4"));
            let mut trozo = Trozo::abrir(&ruta, (ancho, alto), (ancho, alto), 10, &tarjeta).unwrap();
            for i in 0..50u64 {
                trozo.escribir(color, desde + i * 100).unwrap();
            }
            trozos.push(TrozoCerrado { ruta, tiempos: trozo.cerrar().unwrap() });
        }

        let segmentos = a_qoi(&trozos, &dir.join("qoi"), 10).unwrap();
        assert_eq!(segmentos.len(), 2);
        assert!(segmentos.iter().all(|s| s.frames[0].patch.is_none()), "cada trozo tiene que empezar entero");

        // Se rescata en el segundo 10 con 8 s de ventana: el corte cae en el 2.
        let sesion = dir.join("sesion");
        let (frames, t0) =
            crate::record::buffer::ensamblar(&segmentos, 2_000, 10_000, 10, &sesion.join("frames.bin")).unwrap();
        assert_eq!(t0, 2_000);
        let dura: u64 = frames.iter().map(|f| u64::from(f.duration_ms)).sum();
        assert_eq!(dura, 8_000, "lo guardado tiene que durar desde el corte hasta ahora");

        let session = SessionData {
            id: "prueba".into(),
            dir: sesion,
            region: Rect { x: 0, y: 0, width: ancho, height: alto },
            fps: 10,
            format: "mp4".into(),
            has_audio: false,
            width: ancho,
            height: alto,
            mp4_path: None,
            audio: None,
            clics: Vec::new(),
            teclas: Vec::new(),
            cursor: Vec::new(),
            cursor_capturado: false,
            formas: Vec::new(),
            punteros: Vec::new(),
            cambios_puntero: Vec::new(),
            marcas_zoom: Vec::new(),
            camara: None,
            escritura: Vec::new(),
            pistas: None,
            frames,
        };
        // El que se ve en cada instante (desde el corte): el ultimo que empezo antes.
        let color_en = |ms: u64| {
            let i = session.frames.iter().rposition(|f| f.timestamp_ms <= ms).unwrap();
            *crate::record::read_frame(&session, i).unwrap().get_pixel(ancho / 2, alto / 2)
        };
        for ms in [0, 2_500, 2_900] {
            let px = color_en(ms);
            assert!(px[0] > 200 && px[1] < 60, "en {ms} ms deberia ser rojo y es {px:?}");
        }
        for ms in [3_000, 5_000, 7_900] {
            let px = color_en(ms);
            assert!(px[1] > 200 && px[0] < 60, "en {ms} ms deberia ser verde y es {px:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_trozo_de_textura_se_lee_de_vuelta() {
        encender();
        let (ancho, alto) = (640u32, 360u32);
        let mut bgra = vec![0u8; (ancho * alto * 4) as usize];
        for (y, fila) in bgra.chunks_exact_mut(ancho as usize * 4).enumerate() {
            for p in fila.chunks_exact_mut(4) {
                p.copy_from_slice(if y < alto as usize / 2 { &[0, 0, 255, 255] } else { &[255, 0, 0, 255] });
            }
        }
        let tarjeta = Tarjeta::nueva().unwrap();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ancho,
            Height: alto,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let inicial = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr().cast(), SysMemPitch: ancho * 4, SysMemSlicePitch: 0 };
        let mut textura = None;
        unsafe { tarjeta.dispositivo.CreateTexture2D(&desc, Some(&inicial), Some(&mut textura)) }.unwrap();
        let textura = textura.unwrap();

        let dir = std::env::temp_dir().join(format!("winshotx-trozo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("trozo-0.mp4");
        // Empieza en el segundo 7 del anillo, a 15 fps: 67 ms entre fotogramas.
        let mut trozo = Trozo::abrir(&ruta, (ancho, alto), (ancho, alto), 15, &tarjeta).unwrap();
        for i in 0..10u64 {
            trozo.escribir(&textura, 7_000 + i * 67).unwrap();
        }
        let tiempos = trozo.cerrar().unwrap();
        assert_eq!(tiempos.len(), 10);

        let mut lector = crate::encode::fondo_video::abrir(&ruta).unwrap();
        let mut leidos = Vec::new();
        while let Some(cuadro) = lector.siguiente().unwrap() {
            let arriba = *cuadro.imagen.get_pixel(ancho / 2, alto / 4);
            let abajo = *cuadro.imagen.get_pixel(ancho / 2, alto * 3 / 4);
            assert!(arriba[0] > 200 && arriba[2] < 50, "arriba deberia ser rojo y es {arriba:?}");
            assert!(abajo[2] > 200 && abajo[0] < 50, "abajo deberia ser azul y es {abajo:?}");
            leidos.push(7_000 + cuadro.desde_ms);
        }
        drop(lector);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(leidos.len(), 10, "un fotograma leido por cada uno escrito");
        // El MP4 encaja cada instante en la rejilla de su ritmo (7268 sale 7266,67 a 15 fps):
        // como mucho medio fotograma. Por eso al rescatar los instantes salen de `tiempos`, en
        // orden, y no de lo que diga el MP4.
        for (escrito, leido) in tiempos.iter().zip(&leidos) {
            assert!(escrito.abs_diff(*leido) <= 1000 / 15 / 2 + 1, "escrito en {escrito}, leido en {leido}");
        }
    }

    /// **La captura le pasa su textura al codificador sin salir de la tarjeta (fase 2).** El
    /// dispositivo se crea igual que el de la captura (`windows_capture::d3d11`, sin el soporte
    /// de video que pedia el banco), la imagen se copia a una muestra de la `Piscina` con
    /// `CopyResource` y `Flush`, y se escribe. Cada fotograma va de un color distinto (rojo y
    /// azul alternos, arriba y abajo cambiados): leido de vuelta, cada uno tiene que tener el
    /// suyo, o es que una muestra se piso antes de que la leyera el codificador. Y lo mismo
    /// encogido a la mitad, que lo hace el procesador de video del escritor.
    #[test]
    fn la_textura_de_la_captura_llega_al_codificador_por_la_piscina() {
        encender();
        let (dispositivo, _) = windows_capture::d3d11::create_d3d_device().unwrap();
        let tarjeta = Tarjeta::de(&dispositivo).unwrap();
        let (ancho, alto) = (640u32, 360u32);
        let rojo_azul = textura(&tarjeta, ancho, alto, [0, 0, 255, 255], [255, 0, 0, 255]);
        let azul_rojo = textura(&tarjeta, ancho, alto, [255, 0, 0, 255], [0, 0, 255, 255]);
        let piscina = Piscina::nueva(&tarjeta, ancho, alto).unwrap();
        let dir = std::env::temp_dir().join(format!("winshotx-piscina-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        for salida in [(ancho, alto), (ancho / 2, alto / 2)] {
            let ruta = dir.join(format!("trozo-{}.mp4", salida.0));
            let mut trozo = Trozo::abrir(&ruta, (ancho, alto), salida, 15, &tarjeta).unwrap();
            let mut vacia = 0;
            for i in 0..30u64 {
                let (muestra, destino) = loop {
                    match piscina.coger().unwrap() {
                        Some(par) => break par,
                        None => {
                            vacia += 1;
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                    }
                };
                let desc = {
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    unsafe { destino.GetDesc(&mut desc) };
                    desc
                };
                assert_eq!(desc.Format, DXGI_FORMAT_B8G8R8A8_UNORM, "la piscina tiene que dar el formato de la captura");
                let origen = if i % 2 == 0 { &rojo_azul } else { &azul_rojo };
                unsafe {
                    tarjeta.contexto.CopyResource(&destino, origen);
                    tarjeta.contexto.Flush();
                }
                trozo.escribir_muestra(&muestra.0, 1_000 + i * 67).unwrap();
            }
            println!("salida {salida:?}: codificador {:?}, piscina vacia {vacia} veces", trozo.codificador());
            let tiempos = trozo.cerrar().unwrap();
            assert_eq!(tiempos.len(), 30);

            let mut lector = crate::encode::fondo_video::abrir(&ruta).unwrap();
            let mut i = 0usize;
            while let Some(cuadro) = lector.siguiente().unwrap() {
                assert_eq!(cuadro.imagen.dimensions(), salida, "el MP4 tiene que salir a la medida pedida");
                let arriba = *cuadro.imagen.get_pixel(salida.0 / 2, salida.1 / 4);
                let abajo = *cuadro.imagen.get_pixel(salida.0 / 2, salida.1 * 3 / 4);
                let (rojo, azul) = if i % 2 == 0 { (arriba, abajo) } else { (abajo, arriba) };
                assert!(rojo[0] > 200 && rojo[2] < 50, "fotograma {i} a {salida:?}: el rojo sale {rojo:?}");
                assert!(azul[2] > 200 && azul[0] < 50, "fotograma {i} a {salida:?}: el azul sale {azul:?}");
                i += 1;
            }
            assert_eq!(i, 30, "un fotograma leido por cada uno escrito");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **El anillo de video entero, sin pantalla:** 18 s a 10 fps con un color por segundo
    /// (rojo, verde, azul, blanco...), pasando por la `Piscina` como en la captura, en un anillo
    /// de 8 s. Cambia de trozo cada 5 s (abriendo el siguiente por adelantado y cerrando el
    /// viejo en otro hilo), tira lo que se sale, y lo rescatado en el segundo 18 dura 8 s y
    /// tiene en cada instante el color de ese segundo. Y al limpiarlo no deja nada en disco.
    #[test]
    fn el_anillo_de_video_poda_y_lo_rescatado_tiene_el_color_de_cada_instante() {
        encender();
        let (dispositivo, _) = windows_capture::d3d11::create_d3d_device().unwrap();
        let tarjeta = Arc::new(Tarjeta::de(&dispositivo).unwrap());
        let (ancho, alto) = (320u32, 192u32);
        let colores = [[0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 255], [255, 255, 255, 255]];
        let texturas: Vec<_> = colores.iter().map(|c| textura(&tarjeta, ancho, alto, *c, *c)).collect();
        let piscina = Piscina::nueva(&tarjeta, ancho, alto).unwrap();
        let dir = std::env::temp_dir().join(format!("winshotx-anillo-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut anillo = AnilloVideo::nuevo(&dir.join("video"), 8_000, 10, (ancho, alto), (ancho, alto)).unwrap();

        let mut mas_trozos = 0;
        for i in 0..180u64 {
            let ts = i * 100;
            let (muestra, destino) = loop {
                if let Some(par) = piscina.coger().unwrap() {
                    break par;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            };
            unsafe {
                tarjeta.contexto.CopyResource(&destino, &texturas[(ts / 1000 % 4) as usize]);
                tarjeta.contexto.Flush();
            }
            anillo.escribir(&muestra, &tarjeta, ts).unwrap();
            let vivos = std::fs::read_dir(dir.join("video")).unwrap().count();
            mas_trozos = mas_trozos.max(vivos);
        }
        assert!(anillo.bytes() > 0, "el anillo no dice lo que ocupa");
        let (codificador, por_tarjeta) = anillo.codificador().unwrap();
        println!("codificador: {codificador} (de la tarjeta: {por_tarjeta}); como mucho {mas_trozos} archivos a la vez");
        // 8 s de ventana en trozos de 5: el que contiene el corte, el de despues, el de ahora y
        // el siguiente abriendose, mas alguno cerrandose. Nunca los cuatro de 18 s y los que vengan.
        assert!(mas_trozos <= 5, "han llegado a estar {mas_trozos} trozos en disco");

        let (trozos, corte, copia) = anillo.instantanea(18_000).unwrap();
        assert_eq!(corte, 10_000);
        let segmentos = rescatar(trozos, &dir.join("qoi"), 10).unwrap();
        drop(copia);
        let sesion = dir.join("sesion");
        let (frames, t0) = crate::record::buffer::ensamblar(&segmentos, corte, 18_000, 10, &sesion.join("frames.bin")).unwrap();
        assert_eq!(t0, 10_000);
        let dura: u64 = frames.iter().map(|f| u64::from(f.duration_ms)).sum();
        assert_eq!(dura, 8_000, "lo rescatado tiene que durar la ventana");
        let session = crate::record::SessionData {
            id: "prueba".into(),
            dir: sesion,
            region: crate::capture::Rect { x: 0, y: 0, width: ancho, height: alto },
            fps: 10,
            format: "mp4".into(),
            has_audio: false,
            width: ancho,
            height: alto,
            mp4_path: None,
            audio: None,
            clics: Vec::new(),
            teclas: Vec::new(),
            cursor: Vec::new(),
            cursor_capturado: false,
            formas: Vec::new(),
            punteros: Vec::new(),
            cambios_puntero: Vec::new(),
            marcas_zoom: Vec::new(),
            camara: None,
            escritura: Vec::new(),
            pistas: None,
            frames,
        };
        for ms in [0u64, 950, 1_000, 2_500, 4_999, 5_000, 6_100, 7_950] {
            let i = session.frames.iter().rposition(|f| f.timestamp_ms <= ms).unwrap();
            let px = *crate::record::read_frame(&session, i).unwrap().get_pixel(ancho / 2, alto / 2);
            // El color de ese segundo del anillo, en RGBA (las texturas iban en BGRA).
            let c = colores[((ms + t0) / 1000 % 4) as usize];
            let esperado = [c[2], c[1], c[0]];
            let cerca = px.0[..3].iter().zip(esperado).all(|(a, b)| a.abs_diff(b) < 40);
            assert!(cerca, "en {ms} ms deberia ser {esperado:?} y es {px:?}");
        }
        anillo.limpiar();
        assert!(!dir.join("video").exists(), "limpiar el anillo tiene que borrar sus trozos");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Un trozo lleva un solo fotograma clave, el primero** (ver `Trozo::abrir`): cinco
    /// segundos a 30 fps con algo que cambia un poco en cada fotograma, y ffprobe los cuenta.
    /// Sin ffprobe en el PATH no puede contarlos y lo dice.
    #[test]
    fn un_trozo_lleva_un_solo_fotograma_clave() {
        encender();
        let tarjeta = Tarjeta::nueva().unwrap();
        let (ancho, alto) = (640u32, 360u32);
        let texturas = [
            textura(&tarjeta, ancho, alto, [100, 100, 100, 255], [180, 180, 180, 255]),
            textura(&tarjeta, ancho, alto, [104, 100, 100, 255], [180, 180, 180, 255]),
        ];
        let ruta = std::env::temp_dir().join(format!("winshotx-un-clave-{}.mp4", std::process::id()));
        let mut trozo = Trozo::abrir(&ruta, (ancho, alto), (ancho, alto), 30, &tarjeta).unwrap();
        for i in 0..150u64 {
            trozo.escribir(&texturas[(i % 2) as usize], i * 1000 / 30).unwrap();
        }
        trozo.cerrar().unwrap();
        let salida = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "frame=key_frame", "-of", "csv=p=0"])
            .arg(&ruta)
            .output();
        let _ = std::fs::remove_file(&ruta);
        let Ok(salida) = salida else {
            println!("sin ffprobe en el PATH: no se pueden contar los fotogramas clave");
            return;
        };
        let texto = String::from_utf8_lossy(&salida.stdout);
        let claves = texto.lines().filter(|l| l.trim().starts_with('1')).count();
        let todos = texto.lines().filter(|l| !l.trim().is_empty()).count();
        assert_eq!(todos, 150, "el trozo deberia tener 150 fotogramas: {texto}");
        assert_eq!(claves, 1, "el trozo lleva {claves} fotogramas clave de {todos}");
    }

    /// **Lo que gasta el anillo en video con la pantalla quieta**, que es casi siempre: nada que
    /// escribir, pero con trozos abiertos (el de ahora y el siguiente, abierto por adelantado).
    /// Mide la CPU del proceso cinco segundos sin escribir nada con 0, 1 y 2 trozos abiertos, con
    /// y sin un fotograma ya escrito (el codificador ya arrancado).
    ///
    ///     cargo test --release --lib medir_los_trozos_en_reposo -- --ignored --nocapture
    #[test]
    #[ignore = "mide: usa el codificador de la tarjeta unos segundos"]
    fn medir_los_trozos_en_reposo() {
        fn cpu() -> f64 {
            use windows::Win32::Foundation::FILETIME;
            use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
            let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) }.unwrap();
            let cien = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            (cien(k) + cien(u)) as f64 / 1e7
        }
        encender();
        let (dispositivo, _) = windows_capture::d3d11::create_d3d_device().unwrap();
        let tarjeta = Arc::new(Tarjeta::de(&dispositivo).unwrap());
        let (ancho, alto) = (1920u32, 1080u32);
        let gris = textura(&tarjeta, ancho, alto, [90, 90, 90, 255], [200, 200, 200, 255]);
        let piscina = Piscina::nueva(&tarjeta, ancho, alto).unwrap();
        let dir = std::env::temp_dir().join(format!("winshotx-reposo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let segundos = std::env::var("WINSHOTX_SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(5u64);
        for (vuelta, (abiertos, con_uno)) in [(0, 0), (1, 0), (1, 1), (2, 1), (0, 0)].into_iter().enumerate() {
            let mut trozos: Vec<Trozo> = (0..abiertos)
                .map(|i| Trozo::abrir(&dir.join(format!("{vuelta}-{i}.mp4")), (ancho, alto), (ancho, alto), 60, &tarjeta).unwrap())
                .collect();
            for trozo in trozos.iter_mut().take(con_uno) {
                let (muestra, destino) = piscina.coger().unwrap().unwrap();
                unsafe {
                    tarjeta.contexto.CopyResource(&destino, &gris);
                    tarjeta.contexto.Flush();
                }
                trozo.escribir_muestra(&muestra.0, 0).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            let (antes, t0) = (cpu(), std::time::Instant::now());
            std::thread::sleep(std::time::Duration::from_secs(segundos));
            let nucleos = (cpu() - antes) / t0.elapsed().as_secs_f64();
            println!("{abiertos} trozos abiertos, {con_uno} con un fotograma: {:.1} % de un nucleo", nucleos * 100.0);
            drop(trozos);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **El mismo escritor con la tarjeta de la captura (sin soporte de video) y con una propia
    /// (con el)**: 1080p a 60 fps durante unos segundos, cada fotograma distinto, por la
    /// `Piscina` como en la captura. Dice la CPU del proceso por fotograma en cada caso.
    ///
    ///     cargo test --release --lib medir_la_tarjeta_con_y_sin_video -- --ignored --nocapture
    #[test]
    #[ignore = "mide: usa el codificador de la tarjeta unos segundos"]
    fn medir_la_tarjeta_con_y_sin_video() {
        fn cpu() -> f64 {
            use windows::Win32::Foundation::FILETIME;
            use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
            let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) }.unwrap();
            let cien = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            (cien(k) + cien(u)) as f64 / 1e7
        }
        encender();
        let (ancho, alto) = (1920u32, 1080u32);
        let segundos = std::env::var("WINSHOTX_SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(4u64);
        let dir = std::env::temp_dir().join(format!("winshotx-con-y-sin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for vuelta in 0..4 {
            let con_video = vuelta % 2 == 1;
            let tarjeta = Arc::new(if con_video {
                Tarjeta::nueva().unwrap()
            } else {
                Tarjeta::de(&windows_capture::d3d11::create_d3d_device().unwrap().0).unwrap()
            });
            let colores = [[200, 40, 40, 255], [40, 200, 40, 255], [40, 40, 200, 255], [220, 220, 220, 255]];
            let texturas: Vec<_> =
                colores.iter().enumerate().map(|(i, c)| textura(&tarjeta, ancho, alto, *c, colores[(i + 1) % 4])).collect();
            let piscina = Piscina::nueva(&tarjeta, ancho, alto).unwrap();
            let mut trozo = Trozo::abrir(&dir.join(format!("{vuelta}.mp4")), (ancho, alto), (ancho, alto), 60, &tarjeta).unwrap();
            let (antes, t0) = (cpu(), std::time::Instant::now());
            let (mut escritos, mut saltados) = (0u64, 0u64);
            while t0.elapsed().as_secs() < segundos {
                let ts = t0.elapsed().as_millis() as u64;
                match piscina.coger().unwrap() {
                    Some((muestra, destino)) => {
                        unsafe {
                            tarjeta.contexto.CopyResource(&destino, &texturas[(escritos % 4) as usize]);
                            tarjeta.contexto.Flush();
                        }
                        trozo.escribir_muestra(&muestra.0, ts).unwrap();
                        escritos += 1;
                    }
                    None => saltados += 1,
                }
                let siguiente = (escritos + saltados) * 1000 / 60;
                if let Some(falta) = siguiente.checked_sub(t0.elapsed().as_millis() as u64) {
                    std::thread::sleep(std::time::Duration::from_millis(falta));
                }
            }
            let gastado = cpu() - antes;
            let real = t0.elapsed().as_secs_f64();
            let (nombre, _) = trozo.codificador().unwrap_or_default();
            println!(
                "{}: {:.1} % de un nucleo, {:.2} ms de CPU por fotograma, {escritos} escritos, {saltados} saltados ({nombre})",
                if con_video { "con soporte de video" } else { "la de la captura   " },
                gastado / real * 100.0,
                gastado * 1000.0 / escritos.max(1) as f64
            );
            drop(trozo.cerrar());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Lo que cuesta mirar si hay codificador** (`hay_codificador`, que pide Ajustes aunque
    /// el anillo este apagado): deja Media Foundation encendido para siempre. Esta prueba no
    /// mide nada por si sola: espera cuatro segundos, mira, y espera otros cuatro, para que la
    /// memoria y los hilos del proceso se lean desde fuera antes y despues.
    #[test]
    #[ignore = "mide desde fuera: hay que leer el proceso mientras espera"]
    fn medir_lo_que_cuesta_mirar_el_codificador() {
        println!("proceso {}", std::process::id());
        std::thread::sleep(std::time::Duration::from_secs(4));
        println!("hay codificador: {}", hay_codificador());
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
}
