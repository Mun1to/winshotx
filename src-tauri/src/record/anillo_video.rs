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

/// Un trozo del anillo: un MP4 que se esta escribiendo, con los instantes de lo que lleva.
pub struct Trozo {
    escritor: IMFSinkWriter,
    flujo: u32,
    /// Lo que dura un fotograma, en unidades de 100 ns.
    dura: i64,
    /// El instante del anillo en el que empieza, en ms: el cero de sus marcas de tiempo.
    pub desde_ms: u64,
    /// El instante del anillo de cada fotograma escrito, en orden. Es el que vale al
    /// rescatar: el MP4 los encaja en la rejilla de su ritmo y los mueve hasta medio fotograma.
    pub tiempos: Vec<u64>,
}

impl Trozo {
    /// Abre `ruta` para escribir en H.264 texturas BGRA de `ancho` x `alto` de la `tarjeta`.
    /// El primer fotograma que se escriba sera clave.
    pub fn abrir(ruta: &Path, ancho: u32, alto: u32, fps: u32, desde_ms: u64, tarjeta: &Tarjeta) -> Result<Self> {
        let fps = fps.max(1);
        let ajustes = atributos(3)?;
        unsafe {
            ajustes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            ajustes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            ajustes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &tarjeta.gestor)?;
        }
        let escritor = unsafe { MFCreateSinkWriterFromURL(&HSTRING::from(ruta.as_os_str()), None, &ajustes) }?;

        let (media, pico) = bitrate(ancho, alto, fps);
        let salida = unsafe { MFCreateMediaType() }?;
        unsafe {
            salida.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            salida.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            salida.SetUINT32(&MF_MT_AVG_BITRATE, media)?;
            salida.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            salida.SetUINT64(&MF_MT_FRAME_SIZE, empaquetar(ancho, alto))?;
            salida.SetUINT64(&MF_MT_FRAME_RATE, empaquetar(fps, 1))?;
            salida.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, empaquetar(1, 1))?;
        }
        let flujo = unsafe { escritor.AddStream(&salida) }?;

        let entrada = unsafe { MFCreateMediaType() }?;
        unsafe {
            entrada.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            entrada.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            entrada.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            entrada.SetUINT64(&MF_MT_FRAME_SIZE, empaquetar(ancho, alto))?;
            entrada.SetUINT64(&MF_MT_FRAME_RATE, empaquetar(fps, 1))?;
            entrada.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, empaquetar(1, 1))?;
        }
        let control = atributos(3)?;
        unsafe {
            control.SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
            )?;
            control.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, media)?;
            control.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, pico)?;
            escritor.SetInputMediaType(flujo, &entrada, &control)?;
            escritor.BeginWriting()?;
        }
        Ok(Self { escritor, flujo, dura: 10_000_000 / i64::from(fps), desde_ms, tiempos: Vec::new() })
    }

    /// Escribe la textura tal como esta en la tarjeta, en el instante `ts_ms` del anillo.
    ///
    /// **Quien la haya llenado tiene que haber hecho `Flush` del contexto antes**: el
    /// codificador la lee por su cuenta, y sin eso lee lo de antes de la copia (medido: graba
    /// negro, `la_textura_llega_al_codificador` del banco).
    pub fn escribir(&mut self, textura: &ID3D11Texture2D, ts_ms: u64) -> Result<()> {
        unsafe {
            let bufer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, textura, 0, false)?;
            let plano: IMF2DBuffer = bufer.cast()?;
            bufer.SetCurrentLength(plano.GetContiguousLength()?)?;
            let muestra = MFCreateSample()?;
            muestra.AddBuffer(&bufer)?;
            muestra.SetSampleTime(ts_ms.saturating_sub(self.desde_ms) as i64 * 10_000)?;
            muestra.SetSampleDuration(self.dura)?;
            self.escritor.WriteSample(self.flujo, &muestra)?;
        }
        self.tiempos.push(ts_ms);
        Ok(())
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

    fn encender() {
        let _ = unsafe {
            windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED)
        };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.unwrap();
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
            let mut trozo = Trozo::abrir(&ruta, ancho, alto, 10, desde, &tarjeta).unwrap();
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
        let _com = unsafe {
            windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED)
        };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.unwrap();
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
        let mut trozo = Trozo::abrir(&ruta, ancho, alto, 15, 7_000, &tarjeta).unwrap();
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
}
