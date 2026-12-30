use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use image::RgbaImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::capture::Rect;
use crate::error::{AppError, Result};

#[cfg(any(windows, target_os = "linux"))]
pub mod anotador;
#[cfg(windows)]
pub mod camara;
pub mod camara_comun;
/// La cámara de Linux: la da el GStreamer del sistema.
#[cfg(target_os = "linux")]
pub use linux::camara;
/// En los demás sistemas no se sabe abrir una cámara: los ajustes la ven vacía.
#[cfg(not(any(windows, target_os = "linux")))]
pub mod camara {
    /// Una cámara conectada, para elegirla en los ajustes.
    #[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase")]
    pub struct Dispositivo {
        pub id: String,
        pub nombre: String,
    }

    /// La orden de los ajustes: qué cámaras hay, para elegir una.
    #[tauri::command]
    pub async fn list_cameras() -> crate::error::Result<Vec<Dispositivo>> {
        Ok(Vec::new())
    }
}
#[cfg(windows)]
pub mod punteros;
#[cfg(windows)]
pub mod audio;
/// El anillo de los ultimos segundos en video (issue #28).
#[cfg(windows)]
pub mod anillo_video;
#[cfg(test)]
mod bench_anillo;
#[cfg(test)]
mod bench_anillo_video;
#[cfg(all(test, windows))]
pub(crate) mod banco_ventana;
// TEMPORAL (S29): la captura de la 0.4.8 para medir antes y despues. Se borra al acabar.
#[cfg(all(test, windows))]
mod viejo_s29;
mod bench_thumbs;
pub mod buffer;
pub mod cola;
pub mod delta;
pub mod disco;
pub mod eco;
pub(crate) mod letras;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod mezcla;
pub mod pastilla;
// S11 (pistas)
pub mod pistas;
pub mod raton;
pub mod realce;
pub mod reloj;
pub mod ritmo;
pub mod teclas;
#[cfg(windows)]
pub mod comparar_gpu;
#[cfg(windows)]
pub mod win;

use delta::Parche;

pub const THUMB_HEIGHT: u32 = 80;

/// Un fotograma dentro del cache: se guarda en QOI, que es sin perdida y muy rapido.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FrameEntry {
    pub index: u32,
    pub timestamp_ms: u64,
    pub duration_ms: u32,
    pub thumb_path: String,
    pub offset: u64,
    pub len: u32,
    /// La zona que cambio respecto al fotograma anterior, o `None` si lo que hay guardado
    /// es el fotograma entero. Ver `delta`: es lo que hace que un minuto de grabacion no
    /// ocupe un gigabyte. Con varias zonas (`parches`) esto es la caja que las abarca, y
    /// sigue diciendo lo unico que todos preguntan: si el fotograma es entero o no.
    pub patch: Option<Parche>,
    /// Las zonas guardadas de verdad, cuando son varias: cada una es un QOI aparte, y van
    /// seguidos en el archivo desde `offset`, en este orden, sumando `len`. Vacio en las
    /// grabaciones de antes del 17 de septiembre de 2026, que guardaban una sola zona (la
    /// de `patch`) con todo el tramo. Ver `delta::zonas_cambiadas` para el porque.
    #[serde(default)]
    pub parches: Vec<Trozo>,
}

/// Una de las zonas de un fotograma guardado a trozos: donde va y cuanto ocupa su QOI.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trozo {
    pub parche: Parche,
    pub len: u32,
}

/// Cada cuantos fotogramas se guarda uno entero. Marca dos cosas a la vez: cuanto trabajo
/// cuesta reconstruir uno cualquiera (como mucho, esto), y cuanto se pierde si un byte del
/// archivo sale mal (como mucho, hasta el siguiente entero).
const FOTOGRAMA_ENTERO_CADA: u32 = 30;

/// Y si lo que ha cambiado ocupa mas que esto, se guarda entero: por encima el recorte no
/// ahorra lo suficiente para pagar el trabajo de reconstruirlo despues.
const PARTE_MAXIMA: f64 = 0.6;

/// El sonido que se grabo, guardado aparte de la imagen.
///
/// Se guarda en crudo (PCM de 16 bits) y no dentro del MP4 de vista previa porque el
/// usuario recorta por fotogramas: al exportar hay que quedarse con el tramo que va del
/// primer fotograma al ultimo, y de un MP4 ya montado eso no se saca sin desmontarlo.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub channels: u16,
    pub sample_rate: u32,
}

impl AudioInfo {
    /// Cuantos bytes ocupa un milisegundo de sonido, con todos sus canales.
    pub fn bytes_por_ms(&self) -> u64 {
        u64::from(self.sample_rate) * u64::from(self.channels) * 2 / 1000
    }

    /// El trozo de archivo que corresponde a ese tramo de tiempo, alineado para no cortar
    /// una muestra por la mitad: media muestra suena a chasquido.
    pub fn tramo(&self, desde_ms: u64, hasta_ms: u64) -> (u64, u64) {
        let bloque = u64::from(self.channels) * 2;
        let alinear = |bytes: u64| bytes / bloque * bloque;
        let inicio = alinear(desde_ms * self.bytes_por_ms());
        let fin = alinear(hasta_ms.max(desde_ms) * self.bytes_por_ms());
        (inicio, fin.saturating_sub(inicio))
    }
}

/// Un puntero leido de Windows durante la grabacion, ya en disco.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PunteroGrabado {
    pub id: u32,
    pub ancho: u32,
    pub alto: u32,
    /// El punto caliente, en pixeles de la propia imagen.
    pub caliente: (u32, u32),
    /// El PNG con la imagen, con transparencia.
    pub archivo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionData {
    pub id: String,
    pub dir: PathBuf,
    pub region: Rect,
    pub fps: u32,
    pub format: String,
    pub has_audio: bool,
    pub width: u32,
    pub height: u32,
    pub mp4_path: Option<PathBuf>,
    #[serde(default)]
    pub audio: Option<AudioInfo>,
    /// Donde y cuando se pulso, en pixeles de la region grabada.
    ///
    /// Se anota SIEMPRE, se haya pedido marcar los clics o no, porque de aqui sale el zoom
    /// que se calcula **al exportar**: quien graba no tiene que decidir antes de grabar si
    /// va a querer que la camara se acerque. Son doce bytes por clic.
    #[serde(default)]
    pub clics: Vec<crate::encode::zoom::Clic>,
    /// Los atajos que se pulsaron, con su texto ya escrito para leerse.
    ///
    /// Se anotan igual que los clics y por lo mismo: la pastilla se dibuja **al exportar**,
    /// asi que quien graba no tiene que decidir antes si va a querer ensennarlos.
    ///
    /// **Solo atajos con modificador, nunca una tecla suelta.** Es la regla de seguridad de
    /// `teclas.rs`, y aqui pesa mas todavia: esto se ESCRIBE EN UN ARCHIVO. Una contrasenna
    /// tecleada durante la grabacion no puede acabar en el disco, y no puede porque una
    /// contrasenna no lleva Ctrl delante.
    #[serde(default)]
    pub teclas: Vec<teclas::Atajo>,
    /// Donde estaba el raton en cada fotograma, en pixeles de la region grabada.
    ///
    /// Un par de enteros por fotograma: a 30 fps, un minuto son 14 KB. Con esto el cursor
    /// se puede dibujar **al exportar**, del tamanno que se pida, en vez de venir cocido
    /// del tamanno que tenga Windows puesto.
    #[serde(default)]
    pub cursor: Vec<(u64, i32, i32)>,
    /// Si el cursor de Windows quedo dentro de los fotogramas.
    ///
    /// Lo necesita el editor para avisar: con el cursor cocido, encender el dibujado deja
    /// DOS punteros en el video, y eso parece un fallo del programa.
    #[serde(default)]
    pub cursor_capturado: bool,
    /// Que forma tenia el puntero y desde cuando: `(ms, forma)`, solo cuando cambia.
    ///
    /// Va aparte del rastro y solo con los cambios porque casi nunca cambia: un minuto de
    /// grabacion son un punnado de entradas. Vacio en las grabaciones de antes de esto, que
    /// se dibujan con la flecha siempre. Las formas son las de `encode::cursor::Forma`.
    #[serde(default)]
    pub formas: Vec<(u64, u8)>,
    /// Las imagenes de verdad de los punteros que hubo puestos, leidas de Windows al
    /// grabar y guardadas como PNG en la carpeta de la sesion. Ver `punteros.rs`.
    #[serde(default)]
    pub punteros: Vec<PunteroGrabado>,
    /// Que puntero de `punteros` estaba puesto y desde cuando: `(ms, id)`, solo al cambiar.
    /// `u32::MAX` es «uno que no se pudo leer»: se dibuja la flecha de siempre.
    #[serde(default)]
    pub cambios_puntero: Vec<(u64, u32)>,
    /// Donde se pulsó la tecla de zoom mientras se grababa (A3). Cada una es un zoom en la
    /// pista del editor.
    #[serde(default)]
    pub marcas_zoom: Vec<crate::contrato::MarcaZoom>,
    /// La webcam, si se grabó (F2).
    #[serde(default)]
    pub camara: Option<crate::contrato::CamaraGrabada>,
    /// Los ratos en los que se escribió, sin ninguna tecla dentro. Ver `TramoEscritura`.
    #[serde(default)]
    pub escritura: Vec<crate::contrato::TramoEscritura>,
    /// S11 (pistas): el sonido del PC y el micrófono, cada uno en su WAV (`pistas.rs`), con
    /// el formato de `audio`. `None` en las grabaciones de antes y en la repetición
    /// instantánea: ahí todo va mezclado en `audio.pcm`.
    #[serde(default)]
    pub pistas: Option<crate::contrato::PistasGrabadas>,
    pub frames: Vec<FrameEntry>,
}

impl SessionData {
    pub fn cache_path(&self) -> PathBuf {
        self.dir.join("frames.bin")
    }

    /// El sonido en crudo, si lo hubo.
    pub fn audio_path(&self) -> PathBuf {
        self.dir.join("audio.pcm")
    }

    pub fn duration_ms(&self) -> u64 {
        self.frames
            .last()
            .map(|f| f.timestamp_ms + f.duration_ms as u64)
            .unwrap_or(0)
    }

    pub fn persist(&self) -> Result<()> {
        std::fs::write(
            self.dir.join("session.json"),
            serde_json::to_string_pretty(self)?,
        )?;
        Ok(())
    }

    /// Lo mismo al acabar de grabar, y si en el disco no cabe ni esto, suelta el final de la
    /// grabacion para hacerle sitio: sin `session.json` no se puede abrir nada de ella.
    pub fn persist_como_sea(&mut self) -> Result<()> {
        self.persist_con(|ruta, texto| std::fs::write(ruta, texto))
    }

    fn persist_con(&mut self, mut escribir: impl FnMut(&Path, &str) -> std::io::Result<()>) -> Result<()> {
        use std::io::ErrorKind::{QuotaExceeded, StorageFull};
        loop {
            let texto = serde_json::to_string_pretty(self)?;
            let Err(error) = escribir(&self.dir.join("session.json"), &texto) else {
                return Ok(());
            };
            if self.frames.len() < 2 || !matches!(error.kind(), StorageFull | QuotaExceeded) {
                return Err(error.into());
            }
            let fin = |f: &FrameEntry| f.offset + u64::from(f.len);
            let hace_falta = texto.len() as u64 + (1 << 20);
            let hasta = self.frames.last().map_or(0, fin).saturating_sub(hace_falta);
            let quedan = self.frames.iter().take_while(|f| fin(f) <= hasta).count();
            self.frames.truncate(quedan.clamp(1, self.frames.len() - 1));
            File::options()
                .write(true)
                .open(self.cache_path())?
                .set_len(self.frames.last().map_or(0, fin))?;
            eprintln!("[grabar] no cabía la sesión: se queda en {} fotogramas", self.frames.len());
        }
    }
}

/// El archivo de los fotogramas. En las pruebas puede tener un tope, para llenarle el disco.
struct Archivo {
    archivo: File,
    #[cfg(test)]
    cabe: Option<u64>,
}

impl Write for Archivo {
    fn write(&mut self, datos: &[u8]) -> std::io::Result<usize> {
        #[cfg(test)]
        if let Some(cabe) = self.cabe.as_mut() {
            // Como un disco de verdad: entra lo que cabe, y al siguiente intento, el error.
            let entra = datos.len().min(*cabe as usize);
            if entra == 0 && !datos.is_empty() {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            *cabe -= entra as u64;
            return self.archivo.write_all(&datos[..entra]).map(|()| entra);
        }
        self.archivo.write(datos)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.archivo.flush()
    }
}

/// Escritor secuencial del cache de fotogramas.
pub struct FrameCache {
    file: BufWriter<Archivo>,
    offset: u64,
    entries: Vec<FrameEntry>,
    /// El ultimo fotograma completo, para poder comparar con el que llega. Ocupa una
    /// imagen en memoria (9 MB a 1920x1200), que es mucho menos de lo que se ahorra en
    /// disco cada segundo.
    anterior: Option<Vec<u8>>,
    desde_entero: u32,
}

impl FrameCache {
    pub fn new(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        std::fs::create_dir_all(dir.join("thumbs"))?;
        Self::en_archivo(&dir.join("frames.bin"))
    }

    /// Un cache que escribe en el archivo que se le diga y no toca nada mas alrededor.
    ///
    /// Lo usa el anillo de `buffer`, que trocea lo grabado en muchos archivos pequennos
    /// para poder tirar los viejos. Cada trozo es un cache suyo, y por eso arranca con un
    /// fotograma entero: sin nada con que comparar, el primero se guarda completo. Eso es
    /// justo lo que hace que un trozo se pueda leer sin los de delante.
    pub fn en_archivo(ruta: &Path) -> Result<Self> {
        if let Some(padre) = ruta.parent() {
            std::fs::create_dir_all(padre)?;
        }
        Ok(Self {
            file: BufWriter::with_capacity(
                1 << 20,
                Archivo {
                    archivo: File::create(ruta)?,
                    #[cfg(test)]
                    cabe: None,
                },
            ),
            offset: 0,
            entries: Vec::new(),
            anterior: None,
            desde_entero: 0,
        })
    }

    /// Devuelve false cuando el fotograma es identico al anterior: en ese caso
    /// no se escribe nada y solo se alarga la duracion del ultimo, como ScreenToGif.
    pub fn push_rgba(&mut self, rgba: &[u8], width: u32, height: u32, ts_ms: u64) -> Result<bool> {
        self.push_rgba_con_pistas(rgba, width, height, ts_ms, None)
    }

    /// Lo mismo, sabiendo que fuera de `pistas` nada ha cambiado desde el ultimo que se
    /// empujo (S29: lo dice Windows). Con pistas solo se compara dentro de ellas; sin
    /// pistas, el fotograma entero, como siempre.
    pub fn push_rgba_con_pistas(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        ts_ms: u64,
        pistas: Option<&[Parche]>,
    ) -> Result<bool> {
        // Que ha cambiado respecto al ultimo guardado, comparando filas enteras de memoria.
        // Esto sustituye al hash que habia antes, que leia un byte de cada cinco: comparar
        // de verdad cuesta lo mismo (una pasada por el fotograma) y no se le escapa nada.
        // El hash muestreaba los bytes 0, 5, 10 y 15 de cada veinte, o sea el rojo de un
        // pixel, el verde del siguiente, el azul del tercero, el alfa del cuarto y NADA del
        // quinto: un cambio que cayera solo en esos pixeles pasaba por identico.
        //
        // Y son ZONAS, no una: dos cambios pequennos y lejanos (el cursor abajo, un icono
        // que gira arriba) se guardan como dos recortes de nada y no como la media
        // pantalla que los abarca. Ver `delta::zonas_cambiadas`.
        let zonas = match self.anterior.as_ref() {
            Some(previo) => {
                let zonas = match pistas {
                    Some(pistas) => delta::zonas_cambiadas_en(previo, rgba, width, height, pistas),
                    None => delta::zonas_cambiadas(previo, rgba, width, height),
                };
                if zonas.is_empty() {
                    return Ok(false);
                }
                Some(zonas)
            }
            None => None,
        };

        // De cada fotograma se guardan solo las zonas que han cambiado. Se guarda entero
        // cuando no hay con que comparar, cuando toca uno de referencia, o cuando ha
        // cambiado tanto que recortar ya no ahorra nada.
        let entero = u64::from(width) * u64::from(height);
        let recortar = zonas
            .filter(|_| self.desde_entero + 1 < FOTOGRAMA_ENTERO_CADA)
            .filter(|zonas| {
                (zonas.iter().map(Parche::pixeles).sum::<u64>() as f64) < entero as f64 * PARTE_MAXIMA
            });

        let (escrito, patch, parches) = match recortar {
            Some(zonas) => {
                let mut escrito = 0usize;
                let mut parches = Vec::with_capacity(zonas.len());
                for zona in &zonas {
                    let encoded = qoi::encode_to_vec(delta::recortar(rgba, width, *zona), zona.width, zona.height)?;
                    self.file.write_all(&encoded)?;
                    escrito += encoded.len();
                    parches.push(Trozo {
                        parche: *zona,
                        len: encoded.len() as u32,
                    });
                }
                (escrito, delta::envolvente(&zonas), parches)
            }
            None => {
                let encoded = qoi::encode_to_vec(rgba, width, height)?;
                self.file.write_all(&encoded)?;
                (encoded.len(), None, Vec::new())
            }
        };

        self.entries.push(FrameEntry {
            index: self.entries.len() as u32,
            timestamp_ms: ts_ms,
            duration_ms: 0,
            thumb_path: String::new(),
            offset: self.offset,
            len: escrito as u32,
            patch,
            parches: parches.clone(),
        });
        self.offset += escrito as u64;
        self.desde_entero = if patch.is_some() {
            self.desde_entero + 1
        } else {
            0
        };
        // El fotograma de referencia se pone al dia copiando SOLO lo que cambio: copiarlo
        // entero eran ocho megabytes por fotograma para dos zonas de cien pixeles.
        match self.anterior.as_mut() {
            Some(previo) if previo.len() == rgba.len() && !parches.is_empty() => {
                for trozo in &parches {
                    delta::copiar_zona(previo, rgba, width, trozo.parche);
                }
            }
            Some(previo) if previo.len() == rgba.len() => previo.copy_from_slice(rgba),
            _ => self.anterior = Some(rgba.to_vec()),
        }
        Ok(true)
    }

    pub fn bytes_written(&self) -> u64 {
        self.offset
    }

    pub fn frame_count(&self) -> usize {
        self.entries.len()
    }

    /// Cierra el fichero y calcula la duracion real de cada fotograma.
    ///
    /// Si lo ultimo ya no entra en el disco, la grabacion acaba en el ultimo fotograma que
    /// llego entero: cada uno solo depende de los de delante, asi que lo anterior vale igual.
    pub fn finish(self, mut total_ms: u64, fallback_fps: u32) -> Result<Vec<FrameEntry>> {
        let Self { mut file, mut entries, .. } = self;
        if let Err(error) = file.flush() {
            let en_disco = file.get_ref().archivo.metadata()?.len();
            let enteros = entries.iter().take_while(|e| e.offset + u64::from(e.len) <= en_disco).count();
            eprintln!("[grabar] no cabe el final ({error}): quedan {enteros} de {} fotogramas", entries.len());
            if enteros == 0 {
                return Err(error.into());
            }
            entries.truncate(enteros);
            total_ms = 0;
            // Sin esto, al soltarlo volveria a intentar escribir lo que no cabe.
            let _ = file.into_parts();
        }
        calcular_duraciones(&mut entries, total_ms, fallback_fps);
        Ok(entries)
    }
}

/// Cuanto dura cada fotograma: lo que tarda en llegar el siguiente. El ultimo no tiene
/// siguiente, asi que se estira hasta el final de la grabacion, y como minimo lo que dure
/// un fotograma a los fps pedidos.
///
/// Va suelta y no dentro de `finish` porque el anillo de `buffer` junta trozos de varios
/// archivos y tiene que rehacer las duraciones sobre la lista ya cosida: la del ultimo
/// fotograma de cada trozo deja de ser la buena en cuanto detras viene otro trozo.
pub fn calcular_duraciones(entries: &mut [FrameEntry], total_ms: u64, fallback_fps: u32) {
    let fallback = u64::from(1000 / fallback_fps.max(1));
    let count = entries.len();
    for i in 0..count {
        let next_ts = if i + 1 < count {
            entries[i + 1].timestamp_ms
        } else {
            total_ms.max(entries[i].timestamp_ms + fallback)
        };
        // Sin techo de verdad: hasta el 28 de octubre de 2026 habia uno de diez segundos, y
        // una pantalla quieta SI se esta asi (Windows no manda fotograma mientras nada
        // cambia). Se comia el tiempo sin decirlo, y con sonido dejaba la imagen por delante
        // de la voz desde ese punto. Las marcas salen de un reloj que no salta, asi que lo
        // que mide el hueco es lo que paso; el GIF ya pone su propio limite al escribir.
        let delta = next_ts.saturating_sub(entries[i].timestamp_ms);
        entries[i].duration_ms = delta.clamp(10, u64::from(u32::MAX)) as u32;
    }
}

/// El ultimo fotograma guardado entero en o antes de `index`. Desde ahi hacia delante
/// solo hay parches, y hay que aplicarlos todos en orden para tener la imagen completa.
fn desde_el_entero(session: &SessionData, index: usize) -> usize {
    (0..=index)
        .rev()
        .find(|&i| session.frames[i].patch.is_none())
        .unwrap_or(0)
}

/// Lee un fotograma leyendo el ultimo entero y pegandole encima los parches que vienen
/// detras. Como se guarda uno entero cada treinta, esto son treinta pegados como mucho.
fn reconstruir(session: &SessionData, index: usize) -> Result<(u32, u32, Vec<u8>)> {
    let mut file = File::open(session.cache_path())?;
    let mut ancho = 0u32;
    let mut alto = 0u32;
    let mut lienzo: Vec<u8> = Vec::new();
    let mut leido = LectorFotogramas::new(&mut file);
    for i in desde_el_entero(session, index)..=index {
        leido.aplicar_en(&session.frames[i], &mut ancho, &mut alto, &mut lienzo)?;
    }
    Ok((ancho, alto, lienzo))
}

/// Un archivo abierto y un buffer que se reutiliza, para no pedir memoria nueva por cada
/// parche cuando se reconstruye una tira entera de fotogramas.
struct LectorFotogramas<'a> {
    file: &'a mut File,
    buffer: Vec<u8>,
}


impl<'a> LectorFotogramas<'a> {
    fn new(file: &'a mut File) -> Self {
        Self {
            file,
            buffer: Vec::new(),
        }
    }

    fn aplicar_en(
        &mut self,
        entry: &FrameEntry,
        ancho: &mut u32,
        alto: &mut u32,
        lienzo: &mut Vec<u8>,
    ) -> Result<()> {
        self.file.seek(SeekFrom::Start(entry.offset))?;
        self.buffer.resize(entry.len as usize, 0);
        self.file.read_exact(&mut self.buffer)?;
        match (entry.patch, entry.parches.is_empty()) {
            (None, _) => {
                let (header, pixels) = qoi::decode_to_vec(&self.buffer)?;
                *ancho = header.width;
                *alto = header.height;
                *lienzo = pixels;
            }
            // Una sola zona con todo el tramo: las grabaciones de antes de las zonas.
            (Some(parche), true) => {
                let (_, pixels) = qoi::decode_to_vec(&self.buffer)?;
                delta::aplicar(lienzo, *ancho, parche, &pixels);
            }
            // Varias zonas, cada una su QOI, seguidas en el tramo.
            (Some(_), false) => {
                let mut desde = 0usize;
                for trozo in &entry.parches {
                    let hasta = desde + trozo.len as usize;
                    let blob = self
                        .buffer
                        .get(desde..hasta)
                        .ok_or_else(|| AppError::Msg("fotograma a trozos mas corto de lo que dice".into()))?;
                    let (_, pixels) = qoi::decode_to_vec(blob)?;
                    delta::aplicar(lienzo, *ancho, trozo.parche, &pixels);
                    desde = hasta;
                }
            }
        }
        Ok(())
    }
}

/// Un lector que va en ORDEN y no vuelve a empezar en cada fotograma.
///
/// `read_frame` reconstruye desde el ultimo fotograma entero, que son hasta treinta parches
/// pegados. Leerlos todos en fila con eso cuesta treinta veces mas de lo necesario, porque
/// para ir del fotograma 100 al 101 basta con pegar UN parche encima de lo que ya se tiene.
///
/// Medido sobre la vista previa del anillo: pasa de 32 a 26 milisegundos por fotograma. El
/// grueso de lo que queda no es leer, es codificar H.264, que cuesta lo que cuesta.
pub struct LectorEnOrden<'a> {
    session: &'a SessionData,
    file: File,
    buffer: Vec<u8>,
    ancho: u32,
    alto: u32,
    lienzo: Vec<u8>,
    /// El ultimo indice que se dibujo, para saber si el que piden viene detras.
    ultimo: Option<usize>,
}

impl<'a> LectorEnOrden<'a> {
    pub fn nuevo(session: &'a SessionData) -> Result<Self> {
        Ok(Self {
            file: File::open(session.cache_path())?,
            session,
            buffer: Vec::new(),
            ancho: 0,
            alto: 0,
            lienzo: Vec::new(),
            ultimo: None,
        })
    }

    /// El fotograma pedido. Si viene justo detras del anterior cuesta un parche; si se
    /// salta hacia atras o hacia delante, se reconstruye desde el entero como siempre.
    pub fn en(&mut self, index: usize) -> Result<RgbaImage> {
        if index >= self.session.frames.len() {
            return Err(AppError::Msg(format!("fotograma {index} inexistente")));
        }
        let desde = match self.ultimo {
            // Hacia delante se sigue parcheando encima de lo que ya esta dibujado, y solo
            // se vuelve al fotograma entero cuando queda mas cerca que el ultimo leido.
            // Asi tambien sale barato leer uno de cada dos, que es lo que hace la vista
            // previa desde que se escribe a treinta por segundo.
            Some(anterior) if index > anterior => {
                (anterior + 1).max(desde_el_entero(self.session, index))
            }
            _ => desde_el_entero(self.session, index),
        };
        let mut lector = LectorFotogramas {
            file: &mut self.file,
            buffer: std::mem::take(&mut self.buffer),
        };
        for i in desde..=index {
            lector.aplicar_en(
                &self.session.frames[i],
                &mut self.ancho,
                &mut self.alto,
                &mut self.lienzo,
            )?;
        }
        self.buffer = lector.buffer;
        self.ultimo = Some(index);
        RgbaImage::from_raw(self.ancho, self.alto, self.lienzo.clone())
            .ok_or_else(|| AppError::Msg("fotograma corrupto en la caché".into()))
    }
}

/// Un lector en orden que va POR DELANTE, en su propio hilo.
///
/// Leer un fotograma (descomprimir su QOI, pegar sus zonas) y hacer algo con el (vestirlo,
/// codificarlo) son dos trabajos que no se pisan. Esto lee los fotogramas que se le digan,
/// en orden, dos por delante de quien los pide: cuando el codificador acaba con uno, el
/// siguiente ya esta leido. Medido el 17 de septiembre de 2026 sobre la vista previa del
/// anillo, con la pantalla de verdad: de 37 a 21 ms por fotograma.
///
/// Los indices se piden en el MISMO orden en que se dieron al crearlo. Pedir otro es un
/// error y no un fotograma equivocado: un video con los fotogramas cambiados de sitio es
/// peor que un video que no sale.
pub struct LectorPorDelante {
    recibir: Option<std::sync::mpsc::Receiver<Result<(usize, RgbaImage)>>>,
    hilo: Option<std::thread::JoinHandle<()>>,
}

impl LectorPorDelante {
    /// Cuantos fotogramas se leen por delante.
    ///
    /// **Cuatro, medido el 17 de octubre de 2026** exportando 1080p en la maquina de
    /// Munir, tres corridas de cada: con dos, 29,2 ms por fotograma; con cuatro, 22,8;
    /// con seis, 31,3. Con dos, un fotograma que tarda mas de la cuenta en leerse (uno
    /// entero detras de una racha de parches) deja al codificador parado, y eso pasa
    /// seguido; con seis, los treinta y tres megabytes en vuelo empiezan a estorbar mas
    /// de lo que ayudan.
    ///
    /// En la vista previa del anillo (540p) la diferencia no se ve: ahi el lector va mas
    /// rapido que el codificador y las medidas se mueven mas entre corridas de lo que
    /// cambia esto, asi que el numero sale de exportar, que es donde se nota.
    const POR_DELANTE: usize = 4;

    pub fn nuevo(session: SessionData, indices: Vec<usize>) -> Self {
        Self::nuevo_con(session, indices, |fotograma| fotograma)
    }

    /// Lo mismo, aplicando `transformar` a cada fotograma en el hilo que lee: lo que se
    /// haga ahi (encoger, por ejemplo) tambien se solapa con el codificador.
    pub fn nuevo_con(
        session: SessionData,
        indices: Vec<usize>,
        transformar: impl Fn(RgbaImage) -> RgbaImage + Send + 'static,
    ) -> Self {
        let (entregar, recibir) = std::sync::mpsc::sync_channel(Self::POR_DELANTE);
        let hilo = std::thread::spawn(move || {
            let mut lector = match LectorEnOrden::nuevo(&session) {
                Ok(lector) => lector,
                Err(error) => {
                    let _ = entregar.send(Err(error));
                    return;
                }
            };
            for indice in indices {
                let leido = lector.en(indice).map(|f| (indice, transformar(f)));
                // Si quien pedia se ha ido (fallo, o cerro), se deja de leer.
                if entregar.send(leido).is_err() {
                    return;
                }
            }
        });
        Self {
            recibir: Some(recibir),
            hilo: Some(hilo),
        }
    }

    /// El siguiente fotograma, que tiene que ser `index`.
    pub fn en(&mut self, index: usize) -> Result<RgbaImage> {
        let recibir = self
            .recibir
            .as_ref()
            .ok_or_else(|| AppError::Msg("el lector ya esta cerrado".into()))?;
        let (leido, fotograma) = recibir
            .recv()
            .map_err(|_| AppError::Msg("el lector se ha cerrado antes de tiempo".into()))??;
        if leido != index {
            return Err(AppError::Msg(format!(
                "se pidio el fotograma {index} y el lector iba por el {leido}"
            )));
        }
        Ok(fotograma)
    }
}

impl Drop for LectorPorDelante {
    fn drop(&mut self) {
        // El receptor se suelta ANTES de esperar al hilo: si no, el hilo se quedaria
        // parado intentando entregar un fotograma que ya nadie va a recoger.
        self.recibir.take();
        if let Some(hilo) = self.hilo.take() {
            let _ = hilo.join();
        }
    }
}

pub fn read_frame(session: &SessionData, index: usize) -> Result<RgbaImage> {
    if index >= session.frames.len() {
        return Err(AppError::Msg(format!("fotograma {index} inexistente")));
    }
    let (ancho, alto, pixeles) = reconstruir(session, index)?;
    RgbaImage::from_raw(ancho, alto, pixeles)
        .ok_or_else(|| AppError::Msg("fotograma corrupto en la caché".into()))
}

/// Las miniaturas propias que lleva una grabacion, como mucho, ademas de la del primer
/// fotograma.
///
/// La tira del editor enseña las que caben, una cada 56 px de ancho por la proporcion de la
/// grabacion y nunca de menos de 24 (`LineaDeTiempo.tsx`, `muestrasDeMiniaturas`): en un
/// editor a pantalla completa en 4K y con una grabacion muy estrecha no llegan a 120. Antes
/// se hacia una por FOTOGRAMA, 1800 con un minuto a 30 fps (3600 con el anillo a 60), y
/// salian todas justo mientras el editor se abria, con todos los nucleos. Con 240 cada hueco
/// de la tira enseña un fotograma a menos de 1/480 de la grabacion del que le toca.
pub const MINIATURAS_MAXIMAS: usize = 240;

/// Las posiciones (en `frames`) de los fotogramas que llevan miniatura propia: el primero,
/// que es el cartel del video al abrir, y `MINIATURAS_MAXIMAS` repartidos por el tiempo igual
/// que los reparte la tira (el fotograma que cubre el centro de cada trozo). Ordenadas y sin
/// repetir. Con pocos fotogramas, todos.
pub(crate) fn con_miniatura(frames: &[FrameEntry]) -> Vec<usize> {
    if frames.len() <= MINIATURAS_MAXIMAS + 1 {
        return (0..frames.len()).collect();
    }
    let ultimo = frames.last().expect("hay fotogramas");
    let total = (ultimo.timestamp_ms + u64::from(ultimo.duration_ms)) as f64;
    let mut elegidos = vec![0usize];
    for k in 0..MINIATURAS_MAXIMAS {
        let ms = ((k as f64 + 0.5) / MINIATURAS_MAXIMAS as f64 * total) as u64;
        // El ultimo que empieza antes de ese instante: lo mismo que `indiceEn` de la tira.
        let p = frames.partition_point(|f| f.timestamp_ms <= ms).saturating_sub(1);
        if elegidos.last() != Some(&p) {
            elegidos.push(p);
        }
    }
    elegidos
}

/// Genera las miniaturas de la tira de tiempo. Se hace en paralelo porque es
/// lo unico que separa al usuario del editor cuando para la grabacion.
///
/// Solo las de `con_miniatura`, y cada fotograma apunta a la mas cercana en el tiempo: la
/// tira pide la de unos pocos fotogramas repartidos, y con video el cartel solo usa la del
/// primero. Sin video el cabezal pide el fotograma entero (`frame_image`) y la miniatura
/// solo se ve el instante que tarda en llegar.
pub fn generate_thumbnails(session: &mut SessionData) -> Result<()> {
    let dir = session.dir.join("thumbs");
    std::fs::create_dir_all(&dir)?;
    let cache_path = session.cache_path();
    let ratio = THUMB_HEIGHT as f32 / session.height.max(1) as f32;
    let thumb_width = ((session.width as f32 * ratio).round() as u32).max(1);

    let elegidos = con_miniatura(&session.frames);
    let mut lleva = vec![false; session.frames.len()];
    for &p in &elegidos {
        lleva[p] = true;
    }
    let ruta = |p: usize| dir.join(format!("{:06}.png", session.frames[p].index));

    // Ya no vale sacar cada miniatura por su cuenta: un fotograma guardado a parches
    // necesita los de delante. Se reparte por GRUPOS, cada uno empezando en un fotograma
    // entero, y dentro del grupo se va reconstruyendo en orden. Asi se sigue usando toda
    // la maquina, que es lo unico que separa a Munir del editor al parar de grabar.
    let mut grupos: Vec<std::ops::Range<usize>> = Vec::new();
    for (p, entry) in session.frames.iter().enumerate() {
        match grupos.last_mut() {
            Some(grupo) if entry.patch.is_some() => grupo.end = p + 1,
            _ => grupos.push(p..p + 1),
        }
    }

    let frames = &session.frames;
    let results: Vec<Result<()>> = grupos
        .par_iter()
        .map(|grupo| -> Result<()> {
            // Hasta el ultimo que lleva miniatura: lo de detras no lo necesita nadie, y un
            // grupo sin ninguna ni se abre.
            let Some(hasta) = grupo.clone().rev().find(|&p| lleva[p]) else {
                return Ok(());
            };
            if (grupo.start..=hasta).all(|p| !lleva[p] || ruta(p).exists()) {
                return Ok(());
            }
            let mut file = File::open(&cache_path)?;
            let mut lector = LectorFotogramas::new(&mut file);
            let mut ancho = 0u32;
            let mut alto = 0u32;
            let mut lienzo: Vec<u8> = Vec::new();
            for p in grupo.start..=hasta {
                // Hay que pasar por todos aunque no lleven miniatura: el siguiente
                // fotograma se apoya en este.
                lector.aplicar_en(&frames[p], &mut ancho, &mut alto, &mut lienzo)?;
                let destino = ruta(p);
                if !lleva[p] || destino.exists() {
                    continue;
                }
                // El lienzo se presta a la imagen y se recupera despues, sin copiarlo:
                // son ocho megabytes por fotograma a 1080p.
                let image = RgbaImage::from_raw(ancho, alto, std::mem::take(&mut lienzo))
                    .ok_or_else(|| AppError::Msg("miniatura corrupta".into()))?;
                // En dos pasos y no con `image::imageops::resize`: aquel tardaba unos 30 ms
                // por miniatura a 1080p, y con novecientos fotogramas eran seis segundos
                // mirando una ventana en blanco antes de que abriera el editor.
                let thumb = crate::encode::escalar::miniatura(&image, thumb_width, THUMB_HEIGHT);
                lienzo = image.into_raw();
                thumb.save(destino)?;
            }
            Ok(())
        })
        .collect();

    for result in results {
        result?;
    }

    // Cada fotograma, la miniatura mas cercana en el tiempo.
    let marcas: Vec<(u64, String)> = elegidos
        .iter()
        .map(|&p| (frames[p].timestamp_ms, ruta(p).to_string_lossy().to_string()))
        .collect();
    let mut k = 0;
    for frame in session.frames.iter_mut() {
        let t = frame.timestamp_ms;
        while k + 1 < marcas.len() && marcas[k + 1].0.abs_diff(t) <= marcas[k].0.abs_diff(t) {
            k += 1;
        }
        frame.thumb_path = marcas.get(k).map(|(_, r)| r.clone()).unwrap_or_default();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una pantalla de mentira: fondo fijo con un cuadrado que se mueve, que es lo que
    /// pasa de verdad al grabar (casi todo quieto y una cosa moviendose).
    fn pantalla(width: u32, height: u32, paso: u32) -> Vec<u8> {
        let mut frame = vec![24u8; (width * height) as usize * 4];
        for (i, byte) in frame.iter_mut().enumerate() {
            if i % 4 == 3 {
                *byte = 255;
            }
        }
        let x0 = (paso * 3) % (width - 8);
        for y in 4..12u32 {
            for x in x0..x0 + 8 {
                let p = ((y * width + x) * 4) as usize;
                frame[p] = 220;
                frame[p + 1] = 40;
                frame[p + 2] = 40;
            }
        }
        frame
    }

    /// Un fondo con grano determinista, que se parece a lo que comprime una pantalla real
    /// mucho mas que un color plano.
    fn con_grano(width: u32, height: u32) -> Vec<u8> {
        let mut frame = vec![0u8; (width * height) as usize * 4];
        let mut semilla: u32 = 0x1234_5678;
        for pixel in frame.chunks_exact_mut(4) {
            semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            pixel[0] = (semilla >> 16) as u8;
            pixel[1] = (semilla >> 8) as u8;
            pixel[2] = semilla as u8;
            pixel[3] = 255;
        }
        frame
    }

    fn pegar_cursor(frame: &mut [u8], width: u32, paso: u32) {
        let x0 = (paso * 3) % (width - 16);
        for y in 4..20u32 {
            for x in x0..x0 + 16 {
                let p = ((y * width + x) * 4) as usize;
                frame[p] = 255;
                frame[p + 1] = 255;
                frame[p + 2] = 255;
            }
        }
    }

    fn carpeta(nombre: &str) -> PathBuf {
        let unico = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("winshotx-test-{nombre}-{unico}"));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sesion_de(dir: &Path, frames: Vec<FrameEntry>, width: u32, height: u32) -> SessionData {
        SessionData {
            id: "test".into(),
            dir: dir.to_path_buf(),
            region: Rect {
                x: 0,
                y: 0,
                width,
                height,
            },
            fps: 30,
            format: "mp4".into(),
            has_audio: false,
            width,
            height,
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
        }
    }

    /// Lo que apunta S2 al grabar (las marcas de la tecla de zoom, los ratos de escritura
    /// y la pista de la cámara) llega a `session.json` y se relee tal cual, que es como lo
    /// abre el editor. Y una sesión de antes, sin esos campos, se sigue leyendo.
    #[test]
    fn la_grabacion_nueva_llega_a_la_sesion_y_vuelve() {
        use crate::contrato::{CamaraGrabada, MarcaZoom, TramoEscritura};
        let dir = carpeta("s2-sesion");
        std::fs::create_dir_all(&dir).unwrap();
        let mut sesion = sesion_de(&dir, Vec::new(), 64, 40);
        sesion.marcas_zoom = vec![MarcaZoom { ms: 100, x: 10, y: 20 }, MarcaZoom { ms: 500, x: 30, y: 40 }];
        sesion.escritura = vec![TramoEscritura { desde_ms: 1_000, hasta_ms: 2_300, caret: Some((12, 8)) }];
        sesion.camara = Some(CamaraGrabada {
            archivo: "camara.mp4".into(),
            ancho: 1280,
            alto: 720,
            desfase_ms: 810,
        });
        sesion.persist().unwrap();

        let leida: SessionData =
            serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
        assert_eq!(leida.marcas_zoom, sesion.marcas_zoom);
        assert_eq!(leida.escritura, sesion.escritura);
        assert_eq!(leida.camara, sesion.camara);

        let mut vieja = serde_json::to_value(&sesion).unwrap();
        for campo in ["marcasZoom", "escritura", "camara"] {
            vieja.as_object_mut().unwrap().remove(campo);
        }
        let vieja: SessionData = serde_json::from_value(vieja).expect("una sesión de antes");
        assert!(vieja.marcas_zoom.is_empty() && vieja.escritura.is_empty() && vieja.camara.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Con el disco lleno a mitad de una grabacion se perdia ENTERA: el error de escribir un
    /// fotograma acababa con el hilo que graba antes de guardar la sesion, y al parar no
    /// quedaba nada (30-dic-2026). Lo que ya esta en el disco tiene que valer.
    #[test]
    fn si_el_disco_se_llena_se_queda_lo_grabado_hasta_ahi() {
        let (ancho, alto) = (512u32, 512u32);
        let dir = carpeta("disco-lleno");
        let mut cache = FrameCache::new(&dir).unwrap();
        cache.file.get_mut().cabe = Some(5_000_000);
        let mut originales: Vec<Vec<u8>> = Vec::new();
        let fallo = (0..40u32).find_map(|i| {
            let mut frame = con_grano(ancho, alto);
            frame.rotate_left(i as usize * 4);
            let resultado = cache.push_rgba(&frame, ancho, alto, u64::from(i) * 33);
            originales.push(frame);
            resultado.err()
        });
        assert!(fallo.is_some(), "el disco de mentira no se ha llenado");

        let frames = cache.finish(originales.len() as u64 * 33, 30).expect("se ha perdido la grabacion entera");
        assert!(frames.len() >= 3, "solo quedan {} fotogramas", frames.len());
        assert!(frames.last().unwrap().duration_ms < 100, "el final se ha estirado");
        let sesion = sesion_de(&dir, frames, ancho, alto);
        for i in 0..sesion.frames.len() {
            assert!(read_frame(&sesion, i).unwrap().as_raw() == &originales[i], "el fotograma {i} no es el que se grabo");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Y si tampoco cabe `session.json`, que en una grabacion larga son megas, se le hace
    /// sitio con el final. Lo que queda se abre y se lee igual.
    #[test]
    fn si_no_cabe_la_sesion_se_le_hace_sitio_con_el_final() {
        let (ancho, alto) = (512u32, 512u32);
        let dir = carpeta("sin-sitio-para-la-sesion");
        let mut cache = FrameCache::new(&dir).unwrap();
        let mut originales: Vec<Vec<u8>> = Vec::new();
        for i in 0..8u32 {
            let mut frame = con_grano(ancho, alto);
            frame.rotate_left(i as usize * 4);
            cache.push_rgba(&frame, ancho, alto, u64::from(i) * 33).unwrap();
            originales.push(frame);
        }
        let frames = cache.finish(8 * 33, 30).unwrap();
        let mut sesion = sesion_de(&dir, frames, ancho, alto);
        let archivo = sesion.cache_path();
        // El disco tiene justo lo que ya ocupan los fotogramas.
        let disco = std::fs::metadata(&archivo).unwrap().len();
        sesion
            .persist_con(|ruta, texto| {
                if std::fs::metadata(&archivo)?.len() + texto.len() as u64 > disco {
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                std::fs::write(ruta, texto)
            })
            .expect("se ha perdido la grabacion entera");

        let leida: SessionData =
            serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
        assert!((3..8).contains(&leida.frames.len()), "quedan {} fotogramas", leida.frames.len());
        for i in 0..leida.frames.len() {
            assert!(read_frame(&leida, i).unwrap().as_raw() == &originales[i], "el fotograma {i} no es el que se grabo");
        }

        // Un error que no es de sitio no toca lo grabado.
        let antes = sesion.frames.len();
        assert!(sesion.persist_con(|_, _| Err(std::io::ErrorKind::PermissionDenied.into())).is_err());
        assert_eq!(sesion.frames.len(), antes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lo unico que no se puede negociar: lo que se lee tiene que ser exactamente lo que
    /// se grabo, fotograma a fotograma. Si esto falla, el editor ensenna basura y el video
    /// exportado sale mal, y ademas no se notaria hasta que alguien mirase el resultado.
    #[test]
    fn lo_que_se_lee_es_exactamente_lo_que_se_grabo() {
        let (ancho, alto, cuantos) = (64u32, 40u32, 75usize);
        let dir = carpeta("ida-y-vuelta");
        let originales: Vec<Vec<u8>> = (0..cuantos as u32).map(|i| pantalla(ancho, alto, i)).collect();

        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        for (i, frame) in originales.iter().enumerate() {
            let guardado = cache
                .push_rgba(frame, ancho, alto, i as u64 * 33)
                .expect("no se ha podido escribir");
            assert!(guardado, "el fotograma {i} tenía que entrar, no es igual al anterior");
        }
        let entries = cache.finish(cuantos as u64 * 33, 30).expect("no se ha cerrado");
        let sesion = sesion_de(&dir, entries, ancho, alto);

        for (i, original) in originales.iter().enumerate() {
            let leido = read_frame(&sesion, i).expect("no se ha podido leer");
            assert_eq!(
                leido.as_raw(),
                original,
                "el fotograma {i} no se reconstruye igual"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// El lector que va por delante da los mismos fotogramas que leerlos uno a uno, y se
    /// niega a dar uno fuera de orden.
    #[test]
    fn el_lector_por_delante_lee_lo_mismo_y_solo_en_orden() {
        let (ancho, alto, cuantos) = (64u32, 40u32, 35usize);
        let dir = carpeta("por-delante");
        let mut cache = FrameCache::new(&dir).unwrap();
        for i in 0..cuantos as u32 {
            cache.push_rgba(&pantalla(ancho, alto, i), ancho, alto, u64::from(i) * 33).unwrap();
        }
        let entries = cache.finish(cuantos as u64 * 33, 30).unwrap();
        let sesion = sesion_de(&dir, entries, ancho, alto);

        // Uno de cada dos, como hace la vista previa a 30 fps de un anillo a 60.
        let indices: Vec<usize> = (0..cuantos).step_by(2).collect();
        let mut lector = LectorPorDelante::nuevo(sesion.clone(), indices.clone());
        for &i in &indices {
            assert_eq!(lector.en(i).unwrap().as_raw(), read_frame(&sesion, i).unwrap().as_raw(), "fotograma {i}");
        }

        let mut torcido = LectorPorDelante::nuevo(sesion.clone(), vec![0, 1, 2]);
        assert!(torcido.en(0).is_ok());
        assert!(torcido.en(2).is_err(), "pedir el 2 cuando toca el 1 tiene que fallar");

        // Y con la transformacion en el hilo de lectura.
        let mut chico = LectorPorDelante::nuevo_con(sesion.clone(), vec![3, 4], |f| {
            crate::encode::escalar::reducir(&f, 32, 20)
        });
        assert_eq!(chico.en(3).unwrap().dimensions(), (32, 20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Dos cambios lejanos en el mismo fotograma se guardan como dos zonas, se leen igual
    /// que se escribieron, y ocupan MUCHO menos que la caja que los abarca. Es lo que
    /// estrena el formato a trozos del 17 de septiembre de 2026.
    #[test]
    fn dos_cambios_lejanos_se_guardan_como_dos_zonas_y_se_leen_igual() {
        let (ancho, alto) = (320u32, 200u32);
        let dir = carpeta("dos-zonas");
        let base = pantalla(ancho, alto, 0);
        let mut con_dos = base.clone();
        for (x, y) in [(3u32, 2u32), (310, 195)] {
            let p = ((y * ancho + x) * 4) as usize;
            con_dos[p..p + 4].copy_from_slice(&[255, 0, 255, 255]);
        }
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        cache.push_rgba(&base, ancho, alto, 0).unwrap();
        let antes = cache.bytes_written();
        cache.push_rgba(&con_dos, ancho, alto, 33).unwrap();
        let de_las_zonas = cache.bytes_written() - antes;
        let entries = cache.finish(66, 30).unwrap();
        assert_eq!(entries[1].parches.len(), 2, "tenian que ser dos zonas: {:?}", entries[1].parches);
        assert!(entries[1].patch.is_some(), "no es un fotograma entero");
        // La caja envolvente medi­ria casi toda la pantalla; dos zonas de un pixel son dos
        // cabeceras de QOI y poco mas.
        assert!(de_las_zonas < 200, "dos pixeles han ocupado {de_las_zonas} bytes");

        let sesion = sesion_de(&dir, entries, ancho, alto);
        assert_eq!(read_frame(&sesion, 1).unwrap().as_raw(), &con_dos);
        // Y el siguiente, que compara contra la referencia actualizada por zonas, tambien.
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Y que sirva para algo: grabando una pantalla casi quieta, guardar solo lo que
    /// cambia tiene que ocupar mucho menos que guardar la imagen entera cada vez. Es la
    /// razon de ser de todo esto: a pantalla completa eran 19 MB por segundo.
    #[test]
    fn guardar_solo_lo_que_cambia_ocupa_mucho_menos() {
        let (ancho, alto, cuantos) = (320u32, 200u32, 60u32);
        let dir = carpeta("ahorro");
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        let mut enteros = 0u64;
        for i in 0..cuantos {
            let frame = pantalla(ancho, alto, i);
            enteros += qoi::encode_to_vec(&frame, ancho, alto)
                .expect("no se ha podido comprimir")
                .len() as u64;
            cache
                .push_rgba(&frame, ancho, alto, u64::from(i) * 33)
                .expect("no se ha podido escribir");
        }
        let escrito = cache.bytes_written();
        let _ = cache.finish(u64::from(cuantos) * 33, 30);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            escrito * 3 < enteros,
            "guardando solo lo que cambia se han escrito {escrito} bytes y guardándolo \
             todo serían {enteros}: no llega ni a un tercio de ahorro"
        );
    }

    /// El corte del sonido tiene que caer donde cae el recorte de imagen, y siempre en
    /// una muestra entera: media muestra suena a chasquido, y un byte de desfase arrastra
    /// todo el sonido que viene detras.
    #[test]
    fn el_sonido_se_corta_donde_se_corta_la_imagen() {
        let info = AudioInfo {
            channels: 2,
            sample_rate: 48_000,
        };
        // Dos canales de dos bytes a 48 kHz: 192 bytes por milisegundo.
        assert_eq!(info.bytes_por_ms(), 192);

        // Del segundo 1 al 3: empieza en 192.000 y dura dos segundos.
        let (inicio, largo) = info.tramo(1_000, 3_000);
        assert_eq!(inicio, 192_000);
        assert_eq!(largo, 384_000);

        // Todo alineado a bloques de cuatro bytes, pase lo que pase con los milisegundos.
        let (inicio, largo) = info.tramo(333, 777);
        assert_eq!(inicio % 4, 0, "el principio corta una muestra por la mitad");
        assert_eq!(largo % 4, 0, "y el final también");

        // Un recorte al revés no puede devolver un tamaño dado la vuelta.
        assert_eq!(info.tramo(5_000, 1_000).1, 0);
        assert_eq!(info.tramo(0, 0).1, 0);
    }

    /// La cifra de la META 3, medida en vez de estimada. No corre sola porque tarda unos
    /// segundos: `cargo test --release medir_lo_que_ocupa -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn medir_lo_que_ocupa_un_segundo_de_grabacion() {
        let (ancho, alto, fps) = (1920u32, 1200u32, 30u32);
        let dir = carpeta("medida");
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        let mut enteros = 0u64;
        // Un fondo con grano, no liso: sobre un color plano QOI comprime tanto que la
        // medida saldria bonita y falsa. Una pantalla de verdad tiene texto, iconos y
        // fotos, y ahi es donde se llegaba a los 19 MB por segundo.
        let fondo = con_grano(ancho, alto);
        for i in 0..fps {
            let mut frame = fondo.clone();
            pegar_cursor(&mut frame, ancho, i);
            enteros += qoi::encode_to_vec(&frame, ancho, alto).expect("qoi").len() as u64;
            cache
                .push_rgba(&frame, ancho, alto, u64::from(i) * 33)
                .expect("no se ha podido escribir");
        }
        let escrito = cache.bytes_written();
        let _ = cache.finish(1000, fps);
        let _ = std::fs::remove_dir_all(&dir);
        let mb = |b: u64| b as f64 / 1024.0 / 1024.0;
        println!(
            "un segundo a {ancho}x{alto} y {fps} fps: antes {:.1} MB, ahora {:.2} MB ({:.0} veces menos)",
            mb(enteros),
            mb(escrito),
            enteros as f64 / escrito.max(1) as f64
        );
    }

    /// Cada treinta fotogramas se guarda uno entero, para que reconstruir uno cualquiera
    /// no obligue a recorrer la grabacion desde el principio.
    #[test]
    fn hay_un_fotograma_entero_cada_treinta() {
        let (ancho, alto) = (48u32, 32u32);
        let dir = carpeta("enteros");
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        for i in 0..90u32 {
            cache
                .push_rgba(&pantalla(ancho, alto, i), ancho, alto, u64::from(i) * 33)
                .expect("no se ha podido escribir");
        }
        let entries = cache.finish(90 * 33, 30).expect("no se ha cerrado");
        let _ = std::fs::remove_dir_all(&dir);

        let enteros: Vec<u32> = entries
            .iter()
            .filter(|e| e.patch.is_none())
            .map(|e| e.index)
            .collect();
        assert_eq!(enteros, vec![0, 30, 60], "los enteros no caen donde deberían");
    }

    /// Windows no manda fotograma mientras la pantalla no cambia, asi que un minuto de
    /// grabacion puede acabar con el ultimo fotograma en el segundo veintinueve. Ese
    /// ultimo fotograma tiene que durar hasta el final de lo grabado, no diez segundos.
    #[test]
    fn una_pantalla_quieta_al_final_dura_lo_que_se_grabo() {
        let (ancho, alto) = (32u32, 16u32);
        let dir = carpeta("quieta-al-final");
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        for i in 0..30u32 {
            cache
                .push_rgba(&pantalla(ancho, alto, i), ancho, alto, u64::from(i) * 1000)
                .unwrap();
        }
        let frames = cache.finish(60_000, 30).expect("no se ha cerrado");
        let total: u64 = frames.iter().map(|f| u64::from(f.duration_ms)).sum();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(total, 60_000, "se han grabado sesenta segundos y el video dura {total} ms");
    }

    /// Lo mismo a mitad: dieciseis segundos sin un fotograma son dieciseis segundos de
    /// video. Recortarlos deja la imagen por delante del sonido desde ese punto.
    #[test]
    fn un_tramo_quieto_a_mitad_conserva_su_tiempo() {
        let (ancho, alto) = (32u32, 16u32);
        let dir = carpeta("quieta-a-mitad");
        let mut cache = FrameCache::new(&dir).expect("no se ha podido crear la caché");
        for (paso, ts) in [0u64, 50, 16_050, 16_100].into_iter().enumerate() {
            cache
                .push_rgba(&pantalla(ancho, alto, paso as u32), ancho, alto, ts)
                .unwrap();
        }
        let frames = cache.finish(16_150, 30).expect("no se ha cerrado");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(frames[1].duration_ms, 16_000, "el tramo quieto ha perdido tiempo");
    }

    /// Una grabacion de `cuantos` fotogramas distintos a 30 fps, pequenna para que vaya rapido.
    fn grabacion_de(nombre: &str, cuantos: u32) -> SessionData {
        let dir = std::env::temp_dir().join(format!("winshotx-tira-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (ancho, alto) = (96u32, 54u32);
        let mut cache = FrameCache::new(&dir).unwrap();
        for i in 0..cuantos {
            cache.push_rgba(&pantalla(ancho, alto, i), ancho, alto, u64::from(i) * 1000 / 30).unwrap();
        }
        let frames = cache.finish(u64::from(cuantos) * 1000 / 30, 30).unwrap();
        SessionData {
            id: nombre.into(),
            dir,
            region: Rect { x: 0, y: 0, width: ancho, height: alto },
            fps: 30,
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
        }
    }

    /// S29b: con un minuto, la tira ya no hace una miniatura por fotograma (eran 1800 PNG
    /// justo al abrir el editor) sino las que puede enseñar, y cada fotograma apunta a una
    /// que existe y es de un instante cercano.
    #[test]
    fn la_tira_de_un_minuto_no_hace_una_miniatura_por_fotograma() {
        let mut session = grabacion_de("minuto", 1800);
        assert_eq!(session.frames.len(), 1800, "los 1800 fotogramas son distintos");
        generate_thumbnails(&mut session).unwrap();
        let en_disco = std::fs::read_dir(session.dir.join("thumbs")).unwrap().count();
        assert!(en_disco <= MINIATURAS_MAXIMAS + 1, "{en_disco} PNG para la tira");
        assert!(en_disco >= MINIATURAS_MAXIMAS / 2, "solo {en_disco} PNG: la tira se queda corta");
        let total = 1800.0 * 1000.0 / 30.0;
        for frame in &session.frames {
            assert!(Path::new(&frame.thumb_path).exists(), "{} sin miniatura", frame.index);
            // Su miniatura es la de un fotograma a menos de medio trozo de la tira.
            let suyo: usize = Path::new(&frame.thumb_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse().ok())
                .unwrap();
            let lejos = session.frames[suyo].timestamp_ms.abs_diff(frame.timestamp_ms) as f64;
            assert!(lejos <= total / MINIATURAS_MAXIMAS as f64, "el {} enseña el {suyo}", frame.index);
        }
        // El primero lleva la suya: es el cartel del video al abrir.
        assert!(session.frames[0].thumb_path.ends_with("000000.png"));
        let _ = std::fs::remove_dir_all(&session.dir);
    }

    /// Lo que se ve no cambia: cada miniatura que se sigue haciendo es identica, pixel a
    /// pixel, a la que hacia la tira de antes, que sacaba la de CADA fotograma reconstruyendolo
    /// y reduciendolo igual (comparado con la 0.4.8 traida de git en S29b: 0 distintas).
    #[test]
    fn las_miniaturas_que_quedan_son_las_mismas_que_antes() {
        let mut session = grabacion_de("igual", 600);
        generate_thumbnails(&mut session).unwrap();
        let ancho = ((session.width as f32 * THUMB_HEIGHT as f32 / session.height as f32).round() as u32).max(1);
        let mut comparadas = 0;
        for frame in &session.frames {
            if !frame.thumb_path.ends_with(&format!("{:06}.png", frame.index)) {
                continue;
            }
            let hecha = image::open(&frame.thumb_path).unwrap().to_rgba8();
            let antes = crate::encode::escalar::miniatura(&read_frame(&session, frame.index as usize).unwrap(), ancho, THUMB_HEIGHT);
            assert_eq!(hecha.dimensions(), antes.dimensions());
            assert!(hecha.as_raw() == antes.as_raw(), "la miniatura de {} ha cambiado", frame.index);
            comparadas += 1;
        }
        assert!(comparadas > MINIATURAS_MAXIMAS / 2, "solo {comparadas} comparadas");
        let _ = std::fs::remove_dir_all(&session.dir);
    }

    /// Una grabacion corta sigue teniendo una miniatura por fotograma, como siempre.
    #[test]
    fn una_grabacion_corta_lleva_todas_sus_miniaturas() {
        let mut session = grabacion_de("corta", 90);
        generate_thumbnails(&mut session).unwrap();
        for frame in &session.frames {
            assert!(frame.thumb_path.ends_with(&format!("{:06}.png", frame.index)));
            assert!(Path::new(&frame.thumb_path).exists());
        }
        let _ = std::fs::remove_dir_all(&session.dir);
    }
}
