//! El anillo de los ultimos segundos.
//!
//! Grabar lo que ACABA de pasar tiene un problema que la grabacion normal no tiene: no se
//! sabe cuando empieza. Hay que estar grabando siempre y **tirar lo viejo**, y el cache de
//! `record` solo sabe crecer, porque cada fotograma se guarda como el trozo que cambio
//! respecto al anterior y sin los de delante no se puede dibujar ninguno.
//!
//! La solucion sale de algo que ya estaba: se guarda un fotograma **entero** cada treinta.
//! Eso parte la grabacion en trozos que se pueden leer solos. Aqui cada trozo es un
//! archivo suyo (`FrameCache::en_archivo`), y tirar lo viejo es borrar archivos enteros.
//! Al guardar se cosen los que caen dentro de la ventana en un `frames.bin` normal, del
//! que el editor no tiene por que saber que vino de un anillo.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::{calcular_duraciones, FrameCache, FrameEntry};
use crate::error::{AppError, Result};

/// Cuanto dura cada trozo del anillo.
///
/// Es lo unico que se paga por poder tirar lo viejo: al guardar se conserva desde el
/// ultimo fotograma entero que ya habia empezado, asi que sale hasta un segundo de mas
/// (hay un entero por segundo), no un trozo entero de mas. Trozos mas cortos serian mas
/// archivos abiertos y cerrados sin ganar ni un milisegundo de precision.
pub const SEGMENTO_MS: u64 = 5_000;

/// A cuantos fotogramas por segundo graba el anillo de fabrica.
///
/// **Medido el 29 de agosto de 2026, sobre una partida a pantalla completa a 1920x1080**,
/// que es el peor caso porque cambia la pantalla entera en cada fotograma y el recorte de
/// `delta` no ahorra nada: cada fotograma son 2,3 MB en QOI. A 30 fps eso son 53 MB por
/// segundo, o sea un gigabyte y medio por cada treinta segundos de ventana.
///
/// Se probo guardar en JPEG y **sale peor**: ocupa seis veces menos (353 KB al 82 %) pero
/// cuesta 63 ms por fotograma contra 13, o sea cinco veces mas maquina, y esto corre todo
/// el rato. La medicion esta en `medir_formatos`.
///
/// Asi que se baja el ritmo: quince fotogramas por segundo se ven perfectamente para
/// entender que acaba de pasar, y es la mitad de disco y la mitad de maquina. Se puede
/// subir a treinta o sesenta desde los ajustes, con lo que cuesta escrito al lado, pero de
/// fabrica manda que el portatil de nadie sufra por una funcion que corre sola.
pub const FPS_ANILLO: u32 = 15;

/// Lo que ocupa un fotograma en el PEOR caso, por pixel.
///
/// Medido el 29 de agosto de 2026 sobre una partida a 1920x1080: 2,3 MB en QOI para
/// 2.073.600 pixeles, porque la pantalla cambia entera y el recorte de `delta` no ahorra
/// nada. Un escritorio de trabajo gasta una decima parte de esto.
///
/// Va por pixel y no por fotograma porque el anillo puede grabar a 720p desde una pantalla
/// de 1080p, y entonces cada fotograma ocupa menos de la mitad.
const PEOR_POR_PIXEL: f64 = 2_300_000.0 / (1920.0 * 1080.0);

/// Y el techo duro, se pida lo que se pida. Sesenta segundos a sesenta fotogramas serian
/// ocho gigabytes dando vueltas, y eso ya no es una funcion, es un problema.
const TECHO: u64 = 4 * 1_024 * 1_024 * 1_024;

/// Cuanto disco puede llegar a ocupar el anillo asi configurado.
///
/// Es a la vez el tope que se aplica y **el numero que se le ensenna a quien lo enciende**:
/// los segundos no dicen nada de lo que cuestan, porque una partida escribe diez veces mas
/// que un escritorio y 720p ocupa menos de la mitad que 1080p. Si la pantalla cambia poco
/// no se llega ni de lejos, y si cambia mucho se poda antes de tiempo y la interfaz cuenta
/// los segundos que hay de verdad.
pub fn bytes_max(segundos: u32, fps: u32, ancho: u32, alto: u32) -> u64 {
    let pixeles = f64::from(ancho) * f64::from(alto);
    let por_segundo = pixeles * PEOR_POR_PIXEL * f64::from(fps);
    ((por_segundo * f64::from(segundos)) as u64).min(TECHO)
}

/// Un trozo del anillo: su archivo y lo que hay dentro.
///
/// Los `offset` de sus fotogramas son de SU archivo, no del cosido final.
#[derive(Debug, Clone)]
pub struct Segmento {
    pub ruta: PathBuf,
    pub frames: Vec<FrameEntry>,
}

impl Segmento {
    fn primer_ms(&self) -> u64 {
        self.frames.first().map(|f| f.timestamp_ms).unwrap_or(0)
    }

    /// Lo que ocupan en el archivo todos los fotogramas desde `desde` hasta el final.
    fn tramo(&self, desde: usize) -> Option<(u64, u64)> {
        let primero = self.frames.get(desde)?;
        let ultimo = self.frames.last()?;
        Some((primero.offset, ultimo.offset + u64::from(ultimo.len)))
    }
}

/// Por donde empieza lo que se guarda: el ultimo fotograma **entero** que ya habia
/// empezado cuando arranca la ventana.
///
/// Tiene que ser entero porque los demas son el trozo que cambio respecto al anterior, y
/// uno de esos no se puede dibujar solo. Y se coge el ultimo que empezo ANTES del corte,
/// no el primero de los de despues, porque **ese es el que se estaba viendo** en ese
/// instante. Una pantalla quieta no genera fotogramas: si se cogiera el primero de
/// despues, treinta segundos mirando algo parado se guardarian como medio segundo.
pub fn punto_de_corte(segmentos: &[Segmento], corte_ms: u64) -> Option<(usize, usize)> {
    let mut primero = None;
    let mut anterior = None;
    for (s, segmento) in segmentos.iter().enumerate() {
        for (i, frame) in segmento.frames.iter().enumerate() {
            if frame.patch.is_some() {
                continue;
            }
            if primero.is_none() {
                primero = Some((s, i));
            }
            if frame.timestamp_ms <= corte_ms {
                anterior = Some((s, i));
            } else {
                return anterior.or(primero);
            }
        }
    }
    anterior.or(primero)
}

/// Cose en `destino` todo lo que hay desde el corte hasta el final, y devuelve la lista de
/// fotogramas ya renumerada y con los tiempos empezando en cero, junto con el momento del
/// anillo por el que se empezo a cortar.
///
/// Ese momento hace falta fuera: los clics y el rastro del raton se anotaron con el reloj
/// del anillo, y hay que restarles lo mismo que a los fotogramas o el zoom se acercaria a
/// destiempo.
///
/// Los fotogramas de un trozo van seguidos dentro de su archivo, asi que cada trozo se
/// copia de una vez en vez de fotograma a fotograma: son megabytes leidos de corrido, que
/// es lo que mejor se le da a un disco.
pub fn ensamblar(
    segmentos: &[Segmento],
    corte_ms: u64,
    ahora_ms: u64,
    fps: u32,
    destino: &Path,
) -> Result<(Vec<FrameEntry>, u64)> {
    let Some((s0, i0)) = punto_de_corte(segmentos, corte_ms) else {
        return Err(AppError::Msg("todavía no hay nada que guardar".into()));
    };
    // El reloj empieza donde se pidio, no donde se dibujo el primer fotograma. Si ese
    // fotograma es anterior al corte es porque llevaba ahi un rato, y lo que se guarda son
    // los segundos que se pidieron, ni uno mas: sale un video que dura exactamente eso.
    // Si ese fotograma es ANTERIOR al corte, el video empieza igualmente en el corte: lo
    // que llevaba en pantalla desde antes no se pidio. Y si es posterior, es que no hay
    // tanta historia guardada, y entonces manda el fotograma.
    let entrada = segmentos[s0].frames[i0].timestamp_ms;
    let t0 = corte_ms.max(entrada);

    if let Some(padre) = destino.parent() {
        std::fs::create_dir_all(padre)?;
    }
    let mut salida = BufWriter::with_capacity(1 << 20, File::create(destino)?);
    let mut entries: Vec<FrameEntry> = Vec::new();
    let mut escrito = 0u64;
    let mut buffer: Vec<u8> = Vec::new();

    for (s, segmento) in segmentos.iter().enumerate().skip(s0) {
        let desde = if s == s0 { i0 } else { 0 };
        let Some((inicio, fin)) = segmento.tramo(desde) else {
            continue;
        };
        let mut file = File::open(&segmento.ruta)?;
        file.seek(SeekFrom::Start(inicio))?;
        buffer.resize((fin - inicio) as usize, 0);
        file.read_exact(&mut buffer)?;
        salida.write_all(&buffer)?;

        for frame in &segmento.frames[desde..] {
            entries.push(FrameEntry {
                index: entries.len() as u32,
                timestamp_ms: frame.timestamp_ms.saturating_sub(t0),
                offset: escrito + (frame.offset - inicio),
                thumb_path: String::new(),
                ..frame.clone()
            });
        }
        escrito += fin - inicio;
    }
    salida.flush()?;

    if entries.is_empty() {
        return Err(AppError::Msg("todavía no hay nada que guardar".into()));
    }
    // El ultimo fotograma dura hasta AHORA, no lo que dura uno suelto. Con la pantalla
    // quieta el ultimo puede llevar segundos en pantalla, y darle treinta milisegundos
    // seria guardar un parpadeo de algo que se estuvo viendo todo el rato.
    calcular_duraciones(&mut entries, ahora_ms.saturating_sub(t0), fps);
    Ok((entries, t0))
}

/// El anillo: los trozos vivos y el que se esta escribiendo.
pub struct Anillo {
    dir: PathBuf,
    ventana_ms: u64,
    fps: u32,
    segmentos: VecDeque<Segmento>,
    cache: Option<FrameCache>,
    ruta_actual: PathBuf,
    inicio_ms: u64,
    numero: u32,
    /// Archivos que ya no caben en la ventana pero que todavia no se pueden borrar porque
    /// hay un guardado leyendolos. Sin esto, pulsar dos veces seguidas se comeria el
    /// archivo a mitad de la copia.
    por_borrar: Vec<PathBuf>,
    copiando: Arc<AtomicUsize>,
    bytes_cerrados: u64,
    /// Lo mismo pero sin restar nunca: la poda baja `bytes_cerrados` y este sigue subiendo.
    escritos_totales: u64,
    bytes_max: u64,
}

impl Anillo {
    pub fn nuevo(dir: &Path, ventana_ms: u64, fps: u32, bytes_max: u64) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let ruta_actual = dir.join("trozo-0.bin");
        Ok(Self {
            dir: dir.to_path_buf(),
            ventana_ms,
            fps,
            segmentos: VecDeque::new(),
            cache: Some(FrameCache::en_archivo(&ruta_actual)?),
            ruta_actual,
            inicio_ms: 0,
            numero: 0,
            por_borrar: Vec::new(),
            copiando: Arc::new(AtomicUsize::new(0)),
            bytes_cerrados: 0,
            escritos_totales: 0,
            bytes_max,
        })
    }

    /// Guarda el fotograma y, si toca, cambia de trozo y tira lo que ya no cabe.
    pub fn empujar(&mut self, rgba: &[u8], width: u32, height: u32, ts_ms: u64) -> Result<bool> {
        self.empujar_con_pistas(rgba, width, height, ts_ms, None)
    }

    /// Lo mismo sabiendo que fuera de `pistas` no cambio nada desde el ultimo empujado. Ver
    /// `FrameCache::push_rgba_con_pistas`.
    pub fn empujar_con_pistas(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        ts_ms: u64,
        pistas: Option<&[super::delta::Parche]>,
    ) -> Result<bool> {
        if ts_ms.saturating_sub(self.inicio_ms) >= SEGMENTO_MS {
            self.rotar(ts_ms)?;
            self.podar(ts_ms);
        }
        let cache = self
            .cache
            .as_mut()
            .ok_or_else(|| AppError::Msg("el anillo está cerrado".into()))?;
        cache.push_rgba_con_pistas(rgba, width, height, ts_ms, pistas)
    }

    /// Cierra el trozo que se estaba escribiendo y abre otro.
    ///
    /// El nuevo empieza por un fotograma entero sin que nadie se lo pida: un cache recien
    /// abierto no tiene con que comparar. Eso es justo lo que hace que el trozo se pueda
    /// leer cuando los de delante ya no existan.
    fn rotar(&mut self, ts_ms: u64) -> Result<()> {
        if let Some(cache) = self.cache.take() {
            self.bytes_cerrados += cache.bytes_written();
            self.escritos_totales += cache.bytes_written();
            let frames = cache.finish(ts_ms, self.fps)?;
            if frames.is_empty() {
                // Un trozo sin un solo fotograma es una pantalla que no se movio en cinco
                // segundos. No entra en la lista, asi que hay que borrarlo aqui.
                let _ = std::fs::remove_file(&self.ruta_actual);
            } else {
                self.segmentos.push_back(Segmento {
                    ruta: self.ruta_actual.clone(),
                    frames,
                });
            }
        }
        self.numero += 1;
        self.ruta_actual = self.dir.join(format!("trozo-{}.bin", self.numero));
        self.cache = Some(FrameCache::en_archivo(&self.ruta_actual)?);
        self.inicio_ms = ts_ms;
        Ok(())
    }

    /// Tira los trozos que se salen de la ventana.
    ///
    /// Se conserva el que CONTIENE el corte, no solo los de despues: dentro de el estan
    /// los primeros instantes de lo que se va a guardar.
    fn podar(&mut self, ahora_ms: u64) {
        let corte = ahora_ms.saturating_sub(self.ventana_ms);
        while self.segmentos.len() >= 2
            && (self.segmentos[1].primer_ms() <= corte || self.bytes() > self.bytes_max)
        {
            if let Some(viejo) = self.segmentos.pop_front() {
                self.bytes_cerrados = self
                    .bytes_cerrados
                    .saturating_sub(viejo.tramo(0).map(|(i, f)| f - i).unwrap_or(0));
                self.por_borrar.push(viejo.ruta);
            }
        }
        if self.copiando.load(Ordering::Acquire) == 0 {
            for ruta in self.por_borrar.drain(..) {
                let _ = std::fs::remove_file(ruta);
            }
        }
    }

    /// Lo que hay ahora mismo en la ventana, listo para coserlo en otro hilo.
    ///
    /// Cierra el trozo en curso para que lo ultimo que se grabo entre tambien: mientras se
    /// esta escribiendo, sus ultimos fotogramas viven en un bufer que nadie mas ve.
    ///
    /// Devuelve tambien el momento por el que hay que cortar y un guardian: mientras ese
    /// guardian viva, el anillo no borra ningun archivo aunque se salga de la ventana.
    pub fn instantanea(&mut self, ahora_ms: u64) -> Result<(Vec<Segmento>, u64, Copia)> {
        self.rotar(ahora_ms)?;
        if self.segmentos.is_empty() {
            return Err(AppError::Msg("todavía no hay nada que guardar".into()));
        }
        let copia = Copia::nueva(&self.copiando);
        let corte = ahora_ms.saturating_sub(self.ventana_ms);
        let segmentos = self.segmentos.iter().cloned().collect();
        self.podar(ahora_ms);
        Ok((segmentos, corte, copia))
    }

    /// Todo lo que se ha escrito desde que se abrio el anillo, sin restar lo que se ha
    /// tirado por el camino. Dividido por el tiempo, es el ritmo al que se le da al disco.
    pub fn escritos(&self) -> u64 {
        self.escritos_totales + self.cache.as_ref().map_or(0, |c| c.bytes_written())
    }

    /// Lo que ocupa en disco lo que hay guardado ahora mismo.
    pub fn bytes(&self) -> u64 {
        self.bytes_cerrados + self.cache.as_ref().map_or(0, |c| c.bytes_written())
    }

    /// Cuantos milisegundos hay guardados DE VERDAD.
    ///
    /// No tiene por que ser la ventana: al principio porque todavia se esta llenando, y
    /// con una pantalla que cambia mucho porque el tope de disco tira lo viejo antes de
    /// tiempo. La interfaz ensenna este numero, no el del ajuste: prometer treinta
    /// segundos y dar nueve seria mentir justo cuando alguien va a pulsar la tecla.
    pub fn guardado_ms(&self, ahora_ms: u64) -> u64 {
        let desde = self
            .segmentos
            .front()
            .map(Segmento::primer_ms)
            .unwrap_or(self.inicio_ms);
        ahora_ms.saturating_sub(desde).min(self.ventana_ms)
    }

    /// Cierra el anillo y borra todo lo que dejo en disco.
    pub fn limpiar(mut self) {
        self.cache = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// La imagen que va al anillo: lo que llega de la captura, puesto al dia y guardado.
///
/// **S29.** Hasta la 0.4.8 cada fotograma llegaba ENTERO (ocho megabytes a 1920x1080) y
/// aqui se le daba la vuelta a los colores entero y se comparaba entero con el anterior,
/// aunque solo se hubiera movido el raton: medido en la maquina de Munir, el 57 % de un
/// nucleo con su escritorio de trabajo delante. Ahora la captura manda, cuando Windows
/// sabe decirlo, SOLO las zonas que cambiaron (`win::CapturedFrame::zonas`), y aqui se
/// pegan sobre la copia de la pantalla que se guarda (`actual`), se comparan solo ahi y se
/// guarda solo eso. Con un fotograma entero (el primero, tras una pausa, cada dos segundos
/// de seguro, o en un Windows que no dice las zonas) se hace lo de siempre.
///
/// Esta separada de `replay::Cocina` para que los bancos midan ESTE codigo y no una copia.
pub struct ImagenDelAnillo {
    /// Lo que mide la pantalla que se graba.
    ancho: u32,
    alto: u32,
    /// A que tamanno se guarda, si no es el de la pantalla.
    destino: Option<(u32, u32)>,
    reduccion: Option<crate::encode::escalar::Reduccion>,
    /// La pantalla tal cual esta ahora, en RGBA. Vacio hasta el primer entero.
    actual: Vec<u8>,
    /// La pantalla reducida, si se guarda a menos tamanno.
    escalado: Vec<u8>,
    /// Lo que ha cambiado desde lo ultimo que se guardo. `None` es «no se sabe»: se compara
    /// entero. Vacio es «nada».
    pistas: Option<Vec<super::delta::Parche>>,
}

impl ImagenDelAnillo {
    pub fn nueva(ancho: u32, alto: u32, destino: Option<(u32, u32)>) -> Self {
        Self {
            ancho,
            alto,
            destino,
            reduccion: destino.map(|(w, h)| crate::encode::escalar::Reduccion::nueva(ancho, alto, w, h)),
            actual: Vec::new(),
            escalado: Vec::new(),
            pistas: None,
        }
    }

    fn tamanno(&self) -> usize {
        self.ancho as usize * self.alto as usize * 4
    }

    /// La pantalla como esta ahora, para los bancos.
    #[cfg(all(test, windows))]
    pub(crate) fn actual_para_bancos(&self) -> &Vec<u8> {
        &self.actual
    }

    /// Pone al dia la pantalla con lo que llega de la captura, en BGRA: entero si `zonas`
    /// es `None`, o esas zonas una detras de otra. Devuelve el bufer para reciclarlo.
    ///
    /// Hay que pasarle TODOS los fotogramas con zonas, en orden: cada uno solo dice lo que
    /// cambio desde el anterior. Los enteros si se pueden saltar, porque dejan viejo todo lo
    /// de antes (ver `replay::Cocina::trabajar`).
    pub fn recibir(&mut self, mut bgra: Vec<u8>, zonas: Option<Vec<super::delta::Parche>>) -> Vec<u8> {
        match zonas {
            None => {
                if bgra.len() != self.tamanno() {
                    return bgra;
                }
                crate::recorder::bgra_a_rgba_en_sitio(&mut bgra);
                self.recibir_rgba(bgra)
            }
            Some(zonas) => {
                if self.actual.len() != self.tamanno() {
                    // Zonas sin pantalla debajo: no deberia pasar (la captura empieza
                    // siempre por un entero), y si pasa, el entero de seguro lo arregla.
                    return bgra;
                }
                let fila = self.ancho as usize * 4;
                for (z, tramo) in super::delta::trozos_de_zonas(&zonas) {
                    let Some(pixeles) = bgra.get(tramo) else {
                        self.pistas = None;
                        break;
                    };
                    let largo = z.width as usize * 4;
                    for (i, origen) in pixeles.chunks_exact(largo).enumerate() {
                        let inicio = (z.y as usize + i) * fila + z.x as usize * 4;
                        if let Some(destino) = self.actual.get_mut(inicio..inicio + largo) {
                            crate::recorder::bgra_a_rgba_copiando(origen, destino);
                        }
                    }
                }
                self.sumar_pistas(Some(zonas));
                bgra
            }
        }
    }

    /// Pone al dia la pantalla con un fotograma ENTERO que ya viene en RGBA, que es como lo
    /// da la captura de Linux. Lo que cambio se saca comparando con el anterior, y el bufer
    /// que se devuelve (el de antes) es para reciclarlo.
    ///
    /// Es tambien el final del camino de Windows cuando llega un fotograma entero.
    pub fn recibir_rgba(&mut self, mut rgba: Vec<u8>) -> Vec<u8> {
        if rgba.len() != self.tamanno() {
            return rgba;
        }
        let cambiado = if self.actual.len() == rgba.len() {
            Some(super::delta::zonas_cambiadas(&self.actual, &rgba, self.ancho, self.alto))
        } else {
            None
        };
        std::mem::swap(&mut self.actual, &mut rgba);
        self.sumar_pistas(cambiado);
        rgba
    }

    /// Guarda la pantalla como esta en una grabacion, comparando solo donde cambio algo.
    /// Devuelve si se escribio (false si es igual que la ultima guardada).
    pub fn guardar_en(&mut self, cache: &mut super::FrameCache, ts_ms: u64) -> Result<bool> {
        if self.actual.len() != self.tamanno() {
            return Ok(false);
        }
        let pistas = self.pistas.replace(Vec::new());
        cache.push_rgba_con_pistas(&self.actual, self.ancho, self.alto, ts_ms, pistas.as_deref())
    }

    fn sumar_pistas(&mut self, nuevas: Option<Vec<super::delta::Parche>>) {
        match (self.pistas.as_mut(), nuevas) {
            (Some(pistas), Some(nuevas)) => {
                pistas.extend(nuevas);
                if pistas.len() > 32 {
                    super::delta::juntar_zonas(pistas, 8);
                }
            }
            (_, None) => self.pistas = None,
            // «No se sabe» + algo sigue siendo «no se sabe».
            (None, Some(_)) => {}
        }
    }

    /// Guarda en el anillo la pantalla como esta. Devuelve si se escribio algo (false si
    /// es igual que la ultima guardada).
    pub fn guardar(&mut self, anillo: &mut Anillo, ts_ms: u64) -> Result<bool> {
        if self.actual.len() != self.tamanno() {
            return Ok(false);
        }
        let pistas = self.pistas.replace(Vec::new());
        match (self.destino, self.reduccion.as_ref()) {
            (Some((w, h)), Some(reduccion)) => {
                // Se reduce SOLO lo que cambio y se pega sobre el reducido de antes: reducir
                // 1080p a 720p entero son 10-12 ms de CPU por fotograma. Ver
                // `escalar::Reduccion`.
                let necesita = (w as usize) * (h as usize) * 4;
                let pistas = if self.escalado.len() != necesita {
                    self.escalado = vec![0u8; necesita];
                    None
                } else {
                    pistas
                };
                let afectadas: Option<Vec<_>> = pistas.map(|pistas| {
                    pistas
                        .into_iter()
                        .map(|cambio| {
                            let zona = reduccion.zona_afectada(cambio);
                            reduccion.reducir_zona(&self.actual, zona, &mut self.escalado);
                            zona
                        })
                        .collect()
                });
                if afectadas.is_none() {
                    reduccion.reducir_zona(&self.actual, reduccion.entera(), &mut self.escalado);
                }
                anillo.empujar_con_pistas(&self.escalado, w, h, ts_ms, afectadas.as_deref())
            }
            _ => anillo.empujar_con_pistas(&self.actual, self.ancho, self.alto, ts_ms, pistas.as_deref()),
        }
    }
}

/// Un guardado en curso. Mientras exista, el anillo apunta lo que habria que borrar pero
/// no lo borra: los archivos que se estan copiando tienen que seguir ahi.
pub struct Copia(Arc<AtomicUsize>);

impl Copia {
    pub(crate) fn nueva(contador: &Arc<AtomicUsize>) -> Self {
        contador.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(contador))
    }
}

impl Drop for Copia {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// El sonido de los ultimos segundos, en memoria.
///
/// Aqui no hacen falta trozos ni archivos: el sonido en crudo es una tira de bytes donde
/// cada milisegundo ocupa lo mismo, asi que quedarse con el final es cortar por delante.
/// Treinta segundos en estereo a 48 kHz son seis megabytes.
pub struct AnilloAudio {
    datos: VecDeque<u8>,
    max: usize,
    bytes_por_ms: usize,
    bloque: usize,
}

impl AnilloAudio {
    pub fn nuevo(bytes_por_ms: u64, canales: u16, ventana_ms: u64) -> Self {
        // Un poco mas que la ventana, porque al guardar se conserva desde el ultimo
        // fotograma entero y ese puede caer hasta un segundo antes del corte.
        let max = ((ventana_ms + 2_000) * bytes_por_ms.max(1)) as usize;
        Self {
            datos: VecDeque::new(),
            max,
            bytes_por_ms: bytes_por_ms.max(1) as usize,
            bloque: usize::from(canales.max(1)) * 2,
        }
    }

    pub fn empujar(&mut self, pcm: &[u8]) {
        self.datos.extend(pcm.iter().copied());
        let sobra = self.datos.len().saturating_sub(self.max);
        self.datos.drain(..sobra);
    }

    /// Los ultimos `ms` milisegundos, alineados a muestra entera: media muestra suena a
    /// chasquido. Si no hay tanto guardado, se devuelve lo que haya.
    pub fn ultimos(&self, ms: u64) -> Vec<u8> {
        let quiero = (ms as usize).saturating_mul(self.bytes_por_ms);
        let tengo = self.datos.len().min(quiero);
        let alineado = tengo / self.bloque * self.bloque;
        self.datos
            .iter()
            .skip(self.datos.len() - alineado)
            .copied()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Rect;
    use crate::record::SessionData;

    /// Una pantalla de mentira: fondo fijo y un cuadrado que se mueve, que es lo que pasa
    /// de verdad al grabar (casi todo quieto y una cosa moviendose).
    fn pantalla(ancho: u32, alto: u32, paso: u32) -> Vec<u8> {
        let mut frame = vec![18u8; (ancho * alto) as usize * 4];
        for (i, byte) in frame.iter_mut().enumerate() {
            if i % 4 == 3 {
                *byte = 255;
            }
        }
        let x0 = (paso * 2) % (ancho - 6);
        for y in 3..9u32 {
            for x in x0..x0 + 6 {
                let p = ((y * ancho + x) * 4) as usize;
                frame[p] = 200;
                frame[p + 1] = 30;
                frame[p + 2] = 90;
            }
        }
        frame
    }

    fn temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winshotx-anillo-{nombre}"));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn frame(index: u32, ts: u64, entero: bool) -> FrameEntry {
        FrameEntry {
            index,
            timestamp_ms: ts,
            len: 10,
            offset: u64::from(index) * 10,
            patch: (!entero).then_some(crate::record::delta::Parche {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }),
            ..Default::default()
        }
    }

    /// Lo que no se puede negociar: se empieza por uno entero. Empezar por un parche es
    /// empezar por la diferencia con un fotograma que ya se borro.
    #[test]
    fn el_corte_cae_siempre_en_un_fotograma_entero() {
        let segmentos = vec![
            Segmento {
                ruta: PathBuf::new(),
                frames: vec![frame(0, 0, true), frame(1, 1000, false), frame(2, 2000, true)],
            },
            Segmento {
                ruta: PathBuf::new(),
                frames: vec![frame(0, 5000, true), frame(1, 6000, false)],
            },
        ];
        // El corte cae en mitad del primer trozo, entre dos enteros: se coge el de antes.
        assert_eq!(punto_de_corte(&segmentos, 2500), Some((0, 2)));
        // Justo encima de uno entero: ese mismo.
        assert_eq!(punto_de_corte(&segmentos, 5000), Some((1, 0)));
        // Y si se pide mas de lo que hay guardado, todo lo que hay.
        assert_eq!(punto_de_corte(&segmentos, 0), Some((0, 0)));
    }

    /// Un corte posterior a todo lo guardado no puede devolver un parche suelto.
    #[test]
    fn con_el_corte_pasado_el_final_se_coge_el_ultimo_entero() {
        let segmentos = vec![Segmento {
            ruta: PathBuf::new(),
            frames: vec![frame(0, 0, true), frame(1, 100, false), frame(2, 200, true)],
        }];
        assert_eq!(punto_de_corte(&segmentos, 99_000), Some((0, 2)));
    }

    /// **La prueba que importa**: se cose de verdad y el fotograma cosido se vuelve a
    /// dibujar. Que los trozos existan no dice nada; lo que hay que ver es que la imagen
    /// que sale del archivo cosido es la misma que entro, pixel a pixel.
    #[test]
    fn lo_cosido_se_vuelve_a_dibujar_igual() {
        let (ancho, alto) = (64u32, 32u32);
        let dir = temporal("cose");
        let mut anillo = Anillo::nuevo(&dir.join("anillo"), 10_000, 30, bytes_max(10, 30, 1920, 1080)).unwrap();

        // Veinte segundos a un fotograma cada 250 ms: cuatro trozos de cinco segundos.
        let mut ultimo = Vec::new();
        for paso in 0..80u32 {
            ultimo = pantalla(ancho, alto, paso);
            anillo.empujar(&ultimo, ancho, alto, u64::from(paso) * 250).unwrap();
        }

        let (segmentos, corte, _copia) = anillo.instantanea(20_000).unwrap();
        let destino = dir.join("sesion").join("frames.bin");
        let (frames, t0) = ensamblar(&segmentos, corte, 20_000, 30, &destino).unwrap();
        assert!(t0 >= 9_000, "el corte tiene que caer cerca de la ventana, y cayo en {t0}");

        // La ventana son diez segundos: cuarenta fotogramas, mas lo que sobre por empezar
        // en uno entero. Ni los ochenta enteros ni un punado suelto.
        assert!(
            (40..=60).contains(&frames.len()),
            "han salido {} fotogramas",
            frames.len()
        );
        assert_eq!(frames[0].timestamp_ms, 0, "el tiempo tiene que empezar en cero");
        assert!(frames[0].patch.is_none(), "el primero tiene que ser entero");

        let session = SessionData {
            id: "prueba".into(),
            dir: dir.join("sesion"),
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
        };
        let dibujado = crate::record::read_frame(&session, session.frames.len() - 1).unwrap();
        assert_eq!(dibujado.as_raw(), &ultimo, "el ultimo fotograma no sobrevivio al cosido");

        anillo.limpiar();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Todo lo guardado en el anillo, ya cosido y vuelto a dibujar: (marca, imagen).
    fn leer_lo_guardado(anillo: &mut Anillo, ahora: u64, dir: &Path, ancho: u32, alto: u32) -> Vec<(u64, Vec<u8>)> {
        let (segmentos, corte, _copia) = anillo.instantanea(ahora).unwrap();
        let destino = dir.join("frames.bin");
        // Al coser, el reloj empieza en cero en el primer fotograma guardado: se le suma
        // para comparar con la marca de verdad.
        let (frames, t0) = ensamblar(&segmentos, corte, ahora, 60, &destino).unwrap();
        let session = SessionData {
            id: "prueba".into(),
            dir: dir.to_path_buf(),
            region: Rect { x: 0, y: 0, width: ancho, height: alto },
            fps: 60,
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
        (0..session.frames.len())
            .map(|i| {
                let imagen = crate::record::read_frame(&session, i).unwrap();
                (session.frames[i].timestamp_ms + t0, imagen.into_raw())
            })
            .collect()
    }

    /// **S29, la prueba de calidad del anillo por zonas.** La misma pantalla de mentira se
    /// guarda por los dos caminos: el de siempre (fotograma entero, comparado entero) y el
    /// nuevo (`ImagenDelAnillo` con las zonas holgadas que daria Windows, enteros de vez en
    /// cuando, y tandas de varios fotogramas guardadas de una vez). Lo que sale del anillo
    /// tiene que ser, pixel a pixel, la pantalla que habia en ese instante: a tamanno de
    /// pantalla y reducido.
    #[test]
    fn la_imagen_por_zonas_guarda_lo_mismo_que_la_entera() {
        use crate::record::delta::{self, Parche};
        let (w, h) = (160u32, 90u32);
        let mut s = 11u32;
        let mut azar = move || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s >> 8
        };
        // Un fondo con textura, un cuadrado que cruza, un parpadeo lejos y, cada cincuenta
        // vueltas, media pantalla nueva (lo que obliga a guardar entero).
        let fondo: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { 255 } else { ((i / 4) % 251) as u8 }).collect();
        let mut fuente = Vec::new();
        let mut actual = fondo.clone();
        for paso in 0..240u32 {
            let mut f = actual.clone();
            if paso % 7 != 3 {
                let x0 = (paso * 3) % (w - 8);
                for y in 40..48 {
                    for x in x0..x0 + 8 {
                        let p = ((y * w + x) * 4) as usize;
                        f[p..p + 3].copy_from_slice(&[255, 255, (paso % 256) as u8]);
                    }
                }
                let p = ((5 * w + 150) * 4) as usize;
                f[p] = if paso % 2 == 0 { 0 } else { 255 };
            }
            if paso % 50 == 25 {
                for v in f[(w * 4 * 10) as usize..(w * 4 * 70) as usize].iter_mut() {
                    *v = v.wrapping_add(paso as u8);
                }
                for p in f.chunks_exact_mut(4) {
                    p[3] = 255;
                }
            }
            fuente.push((u64::from(paso) * 16, f.clone()));
            actual = f;
        }
        let a_bgra = |rgba: &[u8]| -> Vec<u8> {
            let mut v = rgba.to_vec();
            crate::recorder::bgra_a_rgba_en_sitio(&mut v);
            v
        };

        for destino in [None, Some((106u32, 60u32))] {
            let dir = temporal(&format!("zonas-{}", destino.is_some()));
            let (gw, gh) = destino.unwrap_or((w, h));
            let mut entera = Anillo::nuevo(&dir.join("entera"), 600_000, 60, u64::MAX).unwrap();
            let mut por_zonas = Anillo::nuevo(&dir.join("zonas"), 600_000, 60, u64::MAX).unwrap();
            let mut imagen = ImagenDelAnillo::nueva(w, h, destino);
            let reduccion = destino.map(|(dw, dh)| crate::encode::escalar::Reduccion::nueva(w, h, dw, dh));
            let como_se_guarda = |rgba: &[u8]| -> Vec<u8> {
                match reduccion.as_ref() {
                    None => rgba.to_vec(),
                    Some(r) => {
                        let mut salida = vec![0u8; (gw * gh * 4) as usize];
                        r.reducir_zona(rgba, r.entera(), &mut salida);
                        salida
                    }
                }
            };

            let mut anterior: Option<&Vec<u8>> = None;
            for (i, (ts, f)) in fuente.iter().enumerate() {
                entera.empujar(&como_se_guarda(f), gw, gh, *ts).unwrap();

                // Lo que mandaria la captura nueva: entero al empezar y cada 37, y si no
                // las zonas que cambiaron, holgadas, una detras de otra en BGRA.
                match anterior {
                    Some(previo) if i % 37 != 0 => {
                        let mut zonas: Vec<Parche> = delta::zonas_cambiadas(previo, f, w, h)
                            .into_iter()
                            .map(|z| {
                                let (x, y) = (z.x.saturating_sub(azar() % 4), z.y.saturating_sub(azar() % 3));
                                Parche {
                                    x,
                                    y,
                                    width: (z.x + z.width + azar() % 5).min(w) - x,
                                    height: (z.y + z.height + azar() % 4).min(h) - y,
                                }
                            })
                            .collect();
                        // Y a veces una zona que Windows da por cambiada sin que cambie nada.
                        if azar() % 3 == 0 {
                            zonas.push(Parche { x: 100, y: 70, width: 20, height: 10 });
                        }
                        if zonas.is_empty() {
                            // Windows no manda nada si nada cambio.
                        } else {
                            let mut empaquetado = Vec::new();
                            for z in &zonas {
                                empaquetado.extend(a_bgra(&delta::recortar(f, w, *z)));
                            }
                            imagen.recibir(empaquetado, Some(zonas));
                        }
                    }
                    _ => {
                        imagen.recibir(a_bgra(f), None);
                    }
                }
                anterior = Some(f);
                // Tandas: a veces llegan dos o tres antes de guardar.
                if azar() % 3 != 0 {
                    imagen.guardar(&mut por_zonas, *ts).unwrap();
                }
            }
            let ahora = fuente.last().unwrap().0 + 16;
            imagen.guardar(&mut por_zonas, ahora - 16).unwrap();

            for (nombre, anillo) in [("entera", &mut entera), ("zonas", &mut por_zonas)] {
                let guardado = leer_lo_guardado(anillo, ahora, &dir.join(format!("sesion-{nombre}")), gw, gh);
                assert!(guardado.len() > 100, "{nombre}: solo {} fotogramas", guardado.len());
                for (ts, pixeles) in &guardado {
                    let original = &fuente.iter().find(|(t, _)| t == ts).expect("una marca que no existe").1;
                    assert!(
                        *pixeles == como_se_guarda(original),
                        "{nombre} {destino:?}: el fotograma de {ts} ms no es la pantalla de ese instante"
                    );
                }
                println!("{nombre} {destino:?}: {} fotogramas, todos exactos", guardado.len());
            }
            entera.limpiar();
            por_zonas.limpiar();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// **El camino de Linux:** la captura manda cada fotograma entero y ya en RGBA, solo
    /// cuando la pantalla cambia. Lo que sale del anillo tiene que ser, pixel a pixel, la
    /// pantalla de ese instante, a su tamanno y reducido, tambien cuando llegan varios antes
    /// de guardar. Y el bufer que se devuelve es el de antes, para que la captura lo recicle.
    #[test]
    fn la_imagen_entera_en_rgba_guarda_la_pantalla_de_cada_instante() {
        let (w, h) = (96u32, 54u32);
        let fuente: Vec<(u64, Vec<u8>)> = (0..150u32).map(|paso| (u64::from(paso) * 66, pantalla(w, h, paso))).collect();
        for destino in [None, Some((64u32, 36u32))] {
            let dir = temporal(&format!("rgba-{}", destino.is_some()));
            let (gw, gh) = destino.unwrap_or((w, h));
            let mut anillo = Anillo::nuevo(&dir.join("anillo"), 600_000, 15, u64::MAX).unwrap();
            let mut imagen = ImagenDelAnillo::nueva(w, h, destino);
            let reduccion = destino.map(|(dw, dh)| crate::encode::escalar::Reduccion::nueva(w, h, dw, dh));
            let como_se_guarda = |rgba: &[u8]| -> Vec<u8> {
                match reduccion.as_ref() {
                    None => rgba.to_vec(),
                    Some(r) => {
                        let mut salida = vec![0u8; (gw * gh * 4) as usize];
                        r.reducir_zona(rgba, r.entera(), &mut salida);
                        salida
                    }
                }
            };

            // Uno de otra medida no entra y vuelve tal cual.
            assert_eq!(imagen.recibir_rgba(vec![1, 2, 3, 4]), vec![1, 2, 3, 4]);
            assert!(!imagen.guardar(&mut anillo, 0).unwrap(), "sin pantalla no hay nada que guardar");

            let mut guardados = Vec::new();
            for (i, (ts, f)) in fuente.iter().enumerate() {
                let devuelto = imagen.recibir_rgba(f.clone());
                match i {
                    0 => assert!(devuelto.is_empty(), "la primera vez no hay bufer de antes"),
                    _ => assert!(devuelto == fuente[i - 1].1, "el bufer devuelto no es el de antes"),
                }
                // Tandas: uno de cada cuatro se queda sin guardar y entra con el siguiente.
                if i % 4 != 2 {
                    assert!(imagen.guardar(&mut anillo, *ts).unwrap(), "el fotograma de {ts} ms no se ha guardado");
                    guardados.push(*ts);
                }
            }
            // Lo mismo otra vez no escribe nada: una pantalla quieta no llena el disco.
            let ultimo = fuente.last().unwrap();
            imagen.recibir_rgba(ultimo.1.clone());
            assert!(!imagen.guardar(&mut anillo, ultimo.0 + 66).unwrap(), "se ha guardado un fotograma repetido");

            let leido = leer_lo_guardado(&mut anillo, ultimo.0 + 132, &dir.join("sesion"), gw, gh);
            assert_eq!(leido.iter().map(|(ts, _)| *ts).collect::<Vec<_>>(), guardados);
            for (ts, pixeles) in &leido {
                let original = &fuente.iter().find(|(t, _)| t == ts).expect("una marca que no existe").1;
                assert!(
                    *pixeles == como_se_guarda(original),
                    "{destino:?}: el fotograma de {ts} ms no es la pantalla de ese instante"
                );
            }
            anillo.limpiar();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Un anillo que corre toda la tarde no puede llenar el disco.
    #[test]
    fn los_trozos_viejos_se_tiran() {
        let (ancho, alto) = (32u32, 16u32);
        let dir = temporal("poda");
        let mut anillo = Anillo::nuevo(&dir, 10_000, 30, bytes_max(10, 30, 1920, 1080)).unwrap();
        for paso in 0..400u32 {
            let frame = pantalla(ancho, alto, paso);
            anillo.empujar(&frame, ancho, alto, u64::from(paso) * 250).unwrap();
        }
        let vivos = std::fs::read_dir(&dir).unwrap().count();
        // Diez segundos de ventana en trozos de cinco: dos o tres archivos, no cien.
        assert!(vivos <= 4, "han quedado {vivos} archivos vivos");
        anillo.limpiar();
    }

    /// Una pantalla que cambia entera (una partida) escribe treinta veces mas que un
    /// escritorio, asi que la ventana en segundos no dice nada de lo que ocupa. El tope de
    /// disco manda por encima del tiempo.
    #[test]
    fn el_tope_de_disco_manda_sobre_los_segundos() {
        let (ancho, alto) = (64u32, 64u32);
        let dir = temporal("tope");
        // Una ventana larguisima, pero medio megabyte de tope.
        let mut anillo = Anillo::nuevo(&dir, 600_000, 30, 512 * 1024).unwrap();
        for paso in 0..200u32 {
            anillo
                .empujar(&pantalla(ancho, alto, paso), ancho, alto, u64::from(paso) * 250)
                .unwrap();
        }
        assert!(
            anillo.bytes() <= 512 * 1024 * 2,
            "el anillo ocupa {} KB con medio mega de tope",
            anillo.bytes() / 1024
        );
        // Y sigue teniendo algo dentro: podar no puede dejarlo vacio.
        let (segmentos, _, _) = anillo.instantanea(50_000).unwrap();
        assert!(!segmentos.is_empty());
        anillo.limpiar();
    }

    /// Que el sonido tampoco crezca sin fin, y que lo que salga sean los ULTIMOS
    /// milisegundos y no los primeros.
    #[test]
    fn el_sonido_se_queda_con_el_final() {
        // Un canal a 1.000 muestras por segundo: dos bytes por milisegundo.
        let mut anillo = AnilloAudio::nuevo(2, 1, 1_000);
        for i in 0..5_000u16 {
            anillo.empujar(&i.to_le_bytes());
        }
        let ultimos = anillo.ultimos(500);
        assert_eq!(ultimos.len(), 1_000);
        let ultima = u16::from_le_bytes([ultimos[998], ultimos[999]]);
        assert_eq!(ultima, 4_999, "lo que sale tiene que acabar en lo ultimo que entro");
    }
}

#[cfg(test)]
mod medir {
    use std::time::Instant;

    /// Cuanto cuesta guardar un fotograma de pantalla en cada formato, sobre una imagen de
    /// verdad (una partida a pantalla completa, que es el peor caso: cambia entera).
    ///
    /// `cargo test --release --lib medir_formatos -- --ignored --nocapture`
    #[test]
    #[ignore = "es una medicion, no una comprobacion"]
    fn medir_formatos() {
        let ruta = std::env::temp_dir().join("winshotx-replay-pantalla/ultimo.png");
        let Ok(imagen) = image::open(&ruta) else {
            println!("no hay imagen en {}; corre antes la prueba con pantalla", ruta.display());
            return;
        };
        let rgba = imagen.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        println!("imagen de {w}x{h}");

        let ahora = Instant::now();
        let qoi = qoi::encode_to_vec(rgba.as_raw(), w, h).unwrap();
        println!("QOI      {:>7} KB en {:>4} ms", qoi.len() / 1024, ahora.elapsed().as_millis());

        for calidad in [70u8, 82, 90] {
            let rgb = image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
            let ahora = Instant::now();
            let mut salida = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut salida, calidad)
                .encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .unwrap();
            println!(
                "JPEG {calidad}  {:>7} KB en {:>4} ms",
                salida.len() / 1024,
                ahora.elapsed().as_millis()
            );
        }
    }
}
