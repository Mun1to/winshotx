//! El codificador de la vista previa que se escribe MIENTRAS se graba, con la cola contada
//! (issue #34).
//!
//! Se usaba el `VideoEncoder` de windows-capture, que guarda una copia de cada fotograma (ocho
//! megabytes a 1080p) en una cola sin tope y no dice cuantos lleva dentro. Con el procesador
//! ocupado el codificador va por detras, la cola crece sin fin y se come la memoria del
//! ordenador entero mientras se graba. Y al parar habia que esperar a que la vaciara.
//!
//! Es el mismo montaje (un `MediaStreamSource` y el `MediaTranscoder` de Windows, con la
//! tarjeta si se puede), con una diferencia: si ya hay `CABEN` esperando, el fotograma NO
//! entra. La vista previa pierde uno; la grabacion, que se guarda aparte y sin perdida, no.
#![cfg(windows)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::Mutex;
use windows::core::{Interface as _, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Core::{
    AudioStreamDescriptor, MediaStreamSample, MediaStreamSource, MediaStreamSourceSampleRequestedEventArgs,
    MediaStreamSourceStartingEventArgs, VideoStreamDescriptor,
};
use windows::Media::MediaProperties::{
    AudioEncodingProperties, ContainerEncodingProperties, MediaEncodingProfile, MediaEncodingSubtypes,
    VideoEncodingProperties,
};
use windows::Media::Transcoding::MediaTranscoder;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::System::Threading::{ThreadPool, WorkItemHandler, WorkItemOptions, WorkItemPriority};

use crate::error::{AppError, Result};

/// Lo que puede esperar en memoria: ocho fotogramas a 1080p, dos en 4K.
const CABEN: u64 = 64 * 1024 * 1024;

/// Un trozo de imagen o de sonido, con su instante en cientos de nanosegundos. `None` cierra.
type Trozo = Option<(Vec<u8>, i64)>;

pub struct Previa {
    imagen: Option<Sender<Trozo>>,
    sonido: Option<Sender<Trozo>>,
    /// Los bytes de imagen que esperan a que el codificador los coja.
    esperando: Arc<AtomicU64>,
    primero: Option<i64>,
    con_sonido: Option<crate::record::audio::Formato>,
    muestras: u64,
    saltados: u64,
    /// El instante del ultimo que no entro, si despues no ha entrado ninguno.
    debe: Option<u64>,
    fuente: MediaStreamSource,
    empezar: i64,
    pedir: i64,
    hilo: Option<JoinHandle<windows::core::Result<()>>>,
    fallo: Arc<AtomicBool>,
}

// La fuente es un objeto de Windows que admite cualquier hilo; quien la usa es uno cada vez.
unsafe impl Send for Previa {}

fn duracion(cientos_ns: i64) -> TimeSpan {
    TimeSpan { Duration: cientos_ns }
}

impl Previa {
    pub fn nueva(
        ruta: &Path,
        (ancho, alto): (u32, u32),
        fps: u32,
        bitrate: u32,
        con_sonido: Option<crate::record::audio::Formato>,
    ) -> Result<Self> {
        Self::abrir(ruta, (ancho, alto), fps, bitrate, con_sonido).map_err(|e| AppError::Msg(e.to_string()))
    }

    fn abrir(
        ruta: &Path,
        (ancho, alto): (u32, u32),
        fps: u32,
        bitrate: u32,
        con_sonido: Option<crate::record::audio::Formato>,
    ) -> windows::core::Result<Self> {
        let perfil = MediaEncodingProfile::new()?;
        let video = VideoEncodingProperties::new()?;
        video.SetSubtype(&MediaEncodingSubtypes::H264()?)?;
        video.SetBitrate(bitrate)?;
        video.SetWidth(ancho)?;
        video.SetHeight(alto)?;
        video.FrameRate()?.SetNumerator(fps)?;
        video.FrameRate()?.SetDenominator(1)?;
        video.PixelAspectRatio()?.SetNumerator(1)?;
        video.PixelAspectRatio()?.SetDenominator(1)?;
        perfil.SetVideo(&video)?;
        let (muestras_por_segundo, canales) =
            con_sonido.map_or((48_000, 2), |f| (f.muestras_por_segundo, u32::from(f.canales)));
        let audio = AudioEncodingProperties::new()?;
        audio.SetSubtype(&MediaEncodingSubtypes::Aac()?)?;
        audio.SetBitrate(192_000)?;
        audio.SetChannelCount(canales)?;
        audio.SetSampleRate(muestras_por_segundo)?;
        audio.SetBitsPerSample(16)?;
        perfil.SetAudio(&audio)?;
        let caja = ContainerEncodingProperties::new()?;
        caja.SetSubtype(&MediaEncodingSubtypes::Mpeg4()?)?;
        perfil.SetContainer(&caja)?;

        let cruda = VideoEncodingProperties::CreateUncompressed(&MediaEncodingSubtypes::Bgra8()?, ancho, alto)?;
        let pcm = AudioEncodingProperties::CreatePcm(muestras_por_segundo, canales, 16)?;
        let fuente = MediaStreamSource::CreateFromDescriptors(
            &VideoStreamDescriptor::Create(&cruda)?,
            &AudioStreamDescriptor::Create(&pcm)?,
        )?;
        fuente.SetBufferTime(duracion(300_000))?;
        let empezar = fuente.Starting(&TypedEventHandler::<MediaStreamSource, MediaStreamSourceStartingEventArgs>::new(
            |_, pide| {
                if let Some(pide) = pide.as_ref() {
                    pide.Request()?.SetActualStartPosition(duracion(0))?;
                }
                Ok(())
            },
        ))?;

        let (imagen, imagen_llega) = channel::<Trozo>();
        let (sonido, sonido_llega) = channel::<Trozo>();
        let esperando = Arc::new(AtomicU64::new(0));
        let pedir = Self::atender(&fuente, imagen_llega, sonido_llega, con_sonido, esperando.clone())?;

        let transcodificador = MediaTranscoder::new()?;
        transcodificador.SetHardwareAccelerationEnabled(true)?;
        // Windows quiere la ruta entera y sin el `\\?\` que le pone `canonicalize`.
        let entera = std::fs::File::create(ruta).and_then(|_| std::fs::canonicalize(ruta)).map_err(|e| {
            windows::core::Error::new(windows::core::HRESULT(0x8007_0003_u32 as i32), e.to_string())
        })?;
        let texto = entera.to_string_lossy();
        let archivo = StorageFile::GetFileFromPathAsync(&HSTRING::from(texto.trim_start_matches(r"\\?\")))?.join()?;
        let destino = archivo.OpenAsync(FileAccessMode::ReadWrite)?.join()?;
        let marcha =
            transcodificador.PrepareMediaStreamSourceTranscodeAsync(&fuente, &destino, &perfil)?.join()?;
        let fallo = Arc::new(AtomicBool::new(false));
        let hilo = std::thread::spawn({
            let fallo = fallo.clone();
            move || {
                let hecho = marcha.TranscodeAsync().and_then(|t| t.join());
                if hecho.is_err() {
                    fallo.store(true, Ordering::Relaxed);
                }
                drop(transcodificador);
                hecho
            }
        });
        Ok(Self {
            imagen: Some(imagen),
            sonido: Some(sonido),
            esperando,
            primero: None,
            con_sonido,
            muestras: 0,
            saltados: 0,
            debe: None,
            fuente,
            empezar,
            pedir,
            hilo: Some(hilo),
            fallo,
        })
    }

    /// Cada vez que Windows pide un trozo se le espera en un hilo de su reserva, nunca en el que
    /// avisa: con el sonido parado, la imagen tiene que poder seguir.
    fn atender(
        fuente: &MediaStreamSource,
        imagen: Receiver<Trozo>,
        sonido: Receiver<Trozo>,
        con_sonido: Option<crate::record::audio::Formato>,
        esperando: Arc<AtomicU64>,
    ) -> windows::core::Result<i64> {
        let (imagen, sonido) = (Arc::new(Mutex::new(imagen)), Arc::new(Mutex::new(sonido)));
        fuente.SampleRequested(
            &TypedEventHandler::<MediaStreamSource, MediaStreamSourceSampleRequestedEventArgs>::new(move |_, pide| {
                let Some(pide) = pide.as_ref() else { return Ok(()) };
                let pedido = pide.Request()?;
                let es_sonido = pedido.StreamDescriptor()?.cast::<AudioStreamDescriptor>().is_ok();
                let aplazado = pedido.GetDeferral()?;
                if es_sonido && con_sonido.is_none() {
                    pedido.SetSample(None)?;
                    return aplazado.Complete();
                }
                let cola = if es_sonido { sonido.clone() } else { imagen.clone() };
                let esperando = esperando.clone();
                ThreadPool::RunWithPriorityAndOptionsAsync(
                    &WorkItemHandler::new(move |_| {
                        let trozo = cola.lock().recv();
                        match trozo {
                            Ok(Some((bytes, ts))) => {
                                // Ya no espera, salga bien o mal lo que viene.
                                if !es_sonido {
                                    esperando.fetch_sub(bytes.len() as u64, Ordering::AcqRel);
                                }
                                let bufer = CryptographicBuffer::CreateFromByteArray(&bytes)?;
                                let muestra = MediaStreamSample::CreateFromBuffer(&bufer, duracion(ts))?;
                                if let Some(f) = con_sonido.filter(|_| es_sonido) {
                                    muestra.SetDuration(duracion(cientos_ns(&f, bytes_a_muestras(&f, bytes.len()))))?;
                                }
                                pedido.SetSample(&muestra)?;
                            }
                            Ok(None) | Err(_) => pedido.SetSample(None)?,
                        }
                        aplazado.Complete()
                    }),
                    WorkItemPriority::Normal,
                    WorkItemOptions::None,
                )?;
                Ok(())
            }),
        )
    }

    /// Un fotograma en BGRA con las filas de abajo arriba, si cabe. Que no quepa no es un
    /// error: el siguiente trae lo de este, y si no viene ninguno, `ponerse_al_dia`.
    pub fn imagen(&mut self, bgra: &[u8], ts_ms: u64) -> Result<()> {
        if !self.cabe(bgra.len()) {
            self.saltados += 1;
            self.debe = Some(ts_ms);
            return self.sigue();
        }
        self.debe = None;
        self.mandar(bgra, ts_ms)
    }

    /// Con la pantalla quieta no llega ningun fotograma mas, y si el ultimo no entro, la vista
    /// previa se quedaria con lo de antes hasta el siguiente cambio. `bgra` es la pantalla de
    /// ahora, que es la del que se salto; se manda con SU instante.
    pub fn ponerse_al_dia(&mut self, bgra: &[u8]) -> Result<()> {
        if self.debe.is_none() || !self.cabe(bgra.len()) {
            return Ok(());
        }
        self.pagar(bgra)
    }

    /// El que cierra la grabacion: no se puede saltar, quepa o no, ni lo que se debiera.
    pub fn ultima_imagen(&mut self, bgra: &[u8], ts_ms: u64) -> Result<()> {
        self.pagar(bgra)?;
        self.mandar(bgra, ts_ms)
    }

    fn pagar(&mut self, bgra: &[u8]) -> Result<()> {
        let Some(ts_ms) = self.debe.take() else { return Ok(()) };
        self.saltados -= 1;
        self.mandar(bgra, ts_ms)
    }

    fn cabe(&self, bytes: usize) -> bool {
        let hay = self.esperando.load(Ordering::Acquire);
        hay == 0 || hay + bytes as u64 <= CABEN
    }

    fn mandar(&mut self, bgra: &[u8], ts_ms: u64) -> Result<()> {
        let ts = ts_ms as i64 * 10_000;
        let primero = *self.primero.get_or_insert(ts);
        self.esperando.fetch_add(bgra.len() as u64, Ordering::AcqRel);
        if let Some(cola) = &self.imagen {
            let _ = cola.send(Some((bgra.to_vec(), ts - primero)));
        }
        self.sigue()
    }

    /// Sonido en enteros de 16 bits. Su instante sale de lo que se lleva mandado.
    pub fn sonido(&mut self, pcm: &[u8]) -> Result<()> {
        let (Some(formato), Some(cola)) = (self.con_sonido, &self.sonido) else { return Ok(()) };
        let _ = cola.send(Some((pcm.to_vec(), cientos_ns(&formato, self.muestras))));
        self.muestras += bytes_a_muestras(&formato, pcm.len());
        self.sigue()
    }

    /// Los fotogramas que no han entrado porque el codificador iba por detras.
    pub fn saltados(&self) -> u64 {
        self.saltados
    }

    fn sigue(&self) -> Result<()> {
        if self.fallo.load(Ordering::Relaxed) {
            return Err(AppError::Msg("el codificador de Windows se ha parado".into()));
        }
        Ok(())
    }

    /// Cierra el archivo, y dice si vale.
    pub fn cerrar(mut self) -> Result<()> {
        self.acabar()
    }

    fn acabar(&mut self) -> Result<()> {
        // Se dice que no hay mas y se cierran las dos colas: quien espere en ellas, sale.
        for cola in [self.imagen.take(), self.sonido.take()].into_iter().flatten() {
            let _ = cola.send(None);
        }
        let Some(hilo) = self.hilo.take() else { return Ok(()) };
        let hecho = hilo.join().map_err(|_| AppError::Msg("el hilo del codificador ha reventado".into()))?;
        let _ = self.fuente.RemoveStarting(self.empezar);
        let _ = self.fuente.RemoveSampleRequested(self.pedir);
        hecho.map_err(|e| AppError::Msg(e.to_string()))
    }
}

impl Drop for Previa {
    fn drop(&mut self) {
        let _ = self.acabar();
    }
}

fn bytes_a_muestras(formato: &crate::record::audio::Formato, bytes: usize) -> u64 {
    bytes as u64 / (u64::from(formato.canales) * 2).max(1)
}

fn cientos_ns(formato: &crate::record::audio::Formato, muestras: u64) -> i64 {
    (i128::from(muestras) * 10_000_000 / i128::from(formato.muestras_por_segundo.max(1))) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le llega mucho mas de lo que puede codificar: no guarda mas de lo que cabe, el archivo
    /// vale y dura lo grabado.
    #[test]
    #[ignore = "necesita el codificador de Windows"]
    fn si_va_por_detras_se_salta_fotogramas_y_no_llena_la_memoria() {
        let dir = std::env::temp_dir().join(format!("winshotx-previa-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("preview.mp4");
        let (ancho, alto) = (1920u32, 1080u32);
        let mut previa = Previa::nueva(&ruta, (ancho, alto), 60, 12_000_000, None).unwrap();
        let mut bgra = vec![90u8; (ancho * alto * 4) as usize];
        let mut peor = 0;
        for i in 0..300u64 {
            let desde = (i as usize * 40_000) % (bgra.len() - 40_000);
            bgra[desde..desde + 40_000].fill((i % 250) as u8);
            previa.imagen(&bgra, i * 16).unwrap();
            peor = peor.max(previa.esperando.load(Ordering::Acquire));
        }
        // La pantalla se queda quieta justo tras uno que no entro: en cuanto hay sitio, va.
        previa.esperando.fetch_add(CABEN, Ordering::AcqRel);
        previa.imagen(&bgra, 4_900).unwrap();
        previa.ponerse_al_dia(&bgra).unwrap();
        assert_eq!(previa.debe, Some(4_900), "sin sitio, se sigue debiendo");
        previa.esperando.fetch_sub(CABEN, Ordering::AcqRel);
        let limite = std::time::Instant::now();
        while previa.debe.is_some() && limite.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            previa.ponerse_al_dia(&bgra).unwrap();
        }
        assert_eq!(previa.debe, None, "la vista previa se queda con la imagen vieja");
        previa.ultima_imagen(&bgra, 5_000).unwrap();
        let saltados = previa.saltados();
        previa.cerrar().unwrap();
        println!("{saltados} saltados de 300; lo peor en la cola, {} MB", peor / 1_000_000);
        assert!(peor <= CABEN, "han esperado {peor} bytes");
        assert!(saltados > 0, "a esta velocidad tenia que ir por detras: la prueba no prueba nada");
        let bytes = std::fs::read(&ruta).unwrap();
        assert!(bytes.len() > 10_000 && &bytes[4..8] == b"ftyp", "no es un MP4");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
