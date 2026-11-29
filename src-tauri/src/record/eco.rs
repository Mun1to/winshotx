//! Quitar del micrófono lo que oyó de los altavoces.
//!
//! Con el sonido del PC y el micrófono puestos a la vez, el micrófono no oye solo a quien
//! habla: oye también los altavoces. Y llega tarde, porque el sonido tiene que salir por el
//! altavoz, cruzar la habitación y pasar por todo lo que el micrófono le haga por dentro. El
//! 29 de noviembre de 2026 Munito grabó un vídeo de la tele con la Insta360 Link 2 Pro de
//! micrófono y los altavoces del portátil, y el MP4 traía la tele dos veces, la segunda
//! **369 ms** después: «se escucha doble». No era la cola de winshotx (10 ms, medido con
//! `audio::tests::el_retraso_de_la_voz`): era el camino del altavoz al micrófono.
//!
//! Aquí se resta al cerrar la grabación, con las dos pistas ya en disco. Las videollamadas lo
//! tienen que hacer en directo y adivinando; aquí sobra lo uno y lo otro, porque **lo que sonó
//! en el PC está grabado aparte** (`pistas::ARCHIVO_PC`), en el mismo reloj que la voz. Así
//! que no hay que adivinar qué es eco, se sabe, y solo hay que averiguar cómo le llega al
//! micrófono:
//!
//! 1. **El retraso**, comparando cuándo cambian una y otra pista (`retraso`). Si el micrófono
//!    no se parece al PC en ningún retraso, no hay eco y el archivo no se toca.
//! 2. **El camino**, por mínimos cuadrados en cada franja de frecuencias (`camino`): cuánto
//!    de cada franja del PC llega al micrófono, y con qué cola de habitación. La voz no se
//!    parece en nada al sonido del PC, así que no tuerce la cuenta aunque se hable encima.
//! 3. **Restarlo**, y apagar lo poco que quede donde solo había eco (`restar`).
//!
//! Va todo desde el disco y a trozos de unos once segundos (`TROZO`), repartidos entre los
//! núcleos: una hora de grabación son 690 MB por pista y no tienen por qué pasar enteros por
//! la memoria, y esto se hace mientras se espera a que se abra el editor.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::ops::{Add, AddAssign, Mul, Sub};
use std::path::Path;

use rayon::prelude::*;

use super::pistas::{EscritorWav, CABECERA_WAV};
use super::AudioInfo;

/// Lo que mide cada ventana de análisis, en muestras: 43 ms a 48 kHz.
const N: usize = 2048;
/// Lo que avanza de una ventana a la siguiente: la mitad, para que al volver a juntarlas
/// sumen exactamente lo que había (`ventana`).
const SALTO: usize = N / 2;
/// Las franjas de frecuencia de una ventana: de cero a la mitad de la frecuencia de muestreo.
const BINS: usize = N / 2 + 1;
/// Cuántas ventanas de cola de habitación se le dan a cada franja: 8 x 21,3 ms son 170 ms.
/// Con ventanas de la mitad y el doble de cola sale lo mismo (medido) y cuesta el doble.
const COLA: usize = 8;
/// Y cuántas antes del retraso medido, por si cae a caballo entre dos ventanas.
const ANTES: usize = 2;
/// El retraso más largo que se busca. Un altavoz Bluetooth con un micrófono que limpia la voz
/// por dentro puede pasar de medio segundo; un segundo es de sobra.
const RETRASO_MAXIMO_MS: u64 = 1_000;
/// Cuánto tiene que parecerse el micrófono al PC en el mejor retraso para creer que hay eco.
/// Con eco de verdad sale de 0,4 para arriba, y sin él, por debajo de 0,07.
const PARECIDO_MINIMO: f64 = 0.12;
/// Cuánto se fía de que lo que queda en una franja es eco y no voz. Medido con
/// `la_voz_se_queda_y_el_eco_se_va`: de 1 a 4 el eco solo baja de 18 a 23 dB y la voz pierde
/// de 0,4 a 0,7 dB; 3 es donde el eco ya no se oye debajo de la tele y la voz sigue igual.
const FUERZA: f64 = 3.0;
/// Lo que se apaga lo que queda donde solo había eco, como mucho: -26 dB. Del todo a cero
/// se oiría cortarse el fondo de la habitación a cada frase.
const SUELO: f64 = 0.05;
/// Lo que mide cada trozo que se reparte entre los núcleos, en ventanas: once segundos a
/// 48 kHz. Cada uno lee además lo de antes que necesita para tener su historia llena.
const TROZO: u64 = 512;
/// Las ventanas que tardan las medias de `restar` en olvidar de dónde empezaron.
const ASENTAR: u64 = 16;

/// Lo que se hizo, para contarlo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EcoQuitado {
    /// Lo que tardaba el sonido del PC en llegar al micrófono.
    pub retraso_ms: u32,
    /// Cuánto bajó la pista del micrófono entera, en decibelios.
    pub bajada_db: f32,
    /// La muestra más alta y el nivel de la voz que queda (`EscritorWav::pico` y `nivel`).
    pub pico: u16,
    pub nivel: u16,
}

/// Quita del WAV del micrófono el eco de lo que sonó en el PC, en el mismo archivo.
///
/// `Ok(None)` si no hay nada que quitar: el PC no sonó, o el micrófono no lo oyó (con cascos,
/// por ejemplo). Entonces el archivo se queda como estaba, byte a byte. El limpio se escribe
/// aparte y solo sustituye al otro si sale entero.
pub fn quitar_eco_del_microfono(microfono: &Path, pc: &Path) -> std::io::Result<Option<EcoQuitado>> {
    let (info, instantes) = abrir(microfono)?;
    let (info_pc, _) = abrir(pc)?;
    if info.sample_rate != info_pc.sample_rate || info.sample_rate == 0 || instantes == 0 {
        return Ok(None);
    }
    let pistas = Pistas {
        microfono,
        pc,
        instantes,
        ventanas: instantes.div_ceil(SALTO as u64) + 1,
    };
    let Some(retraso) = retraso(&pistas, info.sample_rate)? else {
        return Ok(None);
    };
    let base = retraso.saturating_sub(ANTES);
    let camino = camino(&pistas, base)?;
    let provisional = microfono.with_extension("wav.sin-eco");
    let hecho = match restar(&pistas, base, &camino, &provisional, info) {
        Ok(hecho) => hecho,
        Err(error) => {
            let _ = std::fs::remove_file(&provisional);
            return Err(error);
        }
    };
    std::fs::rename(&provisional, microfono)?;
    let ms = (retraso * SALTO) as u64 * 1000 / u64::from(info.sample_rate);
    Ok(Some(EcoQuitado {
        retraso_ms: ms as u32,
        ..hecho
    }))
}

// --- Leer las dos pistas a la vez, ventana a ventana ---

/// Las dos pistas de una grabación y lo que miden.
struct Pistas<'a> {
    microfono: &'a Path,
    pc: &'a Path,
    instantes: u64,
    /// Las ventanas que caben, contando la de después del final (`Ventanas`).
    ventanas: u64,
}

impl Pistas<'_> {
    /// Los trozos en los que se reparte el trabajo, por orden.
    fn trozos(&self) -> Vec<(u64, u64)> {
        (0..self.ventanas)
            .step_by(TROZO as usize)
            .map(|desde| (desde, (desde + TROZO).min(self.ventanas)))
            .collect()
    }
}

/// El formato y cuántos instantes trae un WAV de los que escribe `EscritorWav`. Se cuenta por
/// el tamaño del archivo y no por la cabecera, que pasadas las seis horas dice el tope.
fn abrir(ruta: &Path) -> std::io::Result<(AudioInfo, u64)> {
    let mut archivo = File::open(ruta)?;
    let mut cabecera = [0u8; CABECERA_WAV as usize];
    archivo.read_exact(&mut cabecera)?;
    if &cabecera[0..4] != b"RIFF" || &cabecera[8..12] != b"WAVE" || &cabecera[36..40] != b"data" {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "no es un WAV de winshotx"));
    }
    let info = AudioInfo {
        channels: u16::from_le_bytes([cabecera[22], cabecera[23]]).max(1),
        sample_rate: u32::from_le_bytes([cabecera[24], cabecera[25], cabecera[26], cabecera[27]]),
    };
    let datos = archivo.metadata()?.len().saturating_sub(CABECERA_WAV);
    Ok((info, datos / (2 * u64::from(info.channels))))
}

/// Un WAV leído en mono, a trozos, desde el instante que se le diga.
struct Lector {
    archivo: BufReader<File>,
    canales: usize,
    bytes: Vec<u8>,
}

impl Lector {
    fn new(ruta: &Path, desde: u64) -> std::io::Result<Self> {
        let (info, _) = abrir(ruta)?;
        let mut archivo = File::open(ruta)?;
        archivo.seek(SeekFrom::Start(CABECERA_WAV + desde * 2 * u64::from(info.channels)))?;
        Ok(Self {
            archivo: BufReader::with_capacity(1 << 16, archivo),
            canales: usize::from(info.channels),
            bytes: Vec::new(),
        })
    }

    /// Llena `destino` con los instantes siguientes, cada uno la media de sus canales. Lo que
    /// no haya, en silencio.
    fn leer(&mut self, destino: &mut [f64]) -> std::io::Result<()> {
        let por_instante = 2 * self.canales;
        self.bytes.resize(destino.len() * por_instante, 0);
        let mut leidos = 0;
        while leidos < self.bytes.len() {
            match self.archivo.read(&mut self.bytes[leidos..])? {
                0 => break,
                n => leidos += n,
            }
        }
        let enteros = leidos / por_instante;
        for (i, hueco) in destino.iter_mut().enumerate() {
            *hueco = if i < enteros {
                let instante = &self.bytes[i * por_instante..(i + 1) * por_instante];
                let suma: f64 = instante
                    .chunks_exact(2)
                    .map(|m| f64::from(i16::from_le_bytes([m[0], m[1]])))
                    .sum();
                suma / self.canales as f64 / 32_768.0
            } else {
                0.0
            };
        }
        Ok(())
    }
}

/// Las dos pistas recorridas a la vez en ventanas que se pisan a medias, ya en frecuencias.
///
/// La ventana `k` cubre los instantes `[(k - 1) * SALTO, (k + 1) * SALTO)`: la primera
/// empieza medio salto antes del principio (en silencio) y la última acaba medio salto
/// después del final, para que todos los instantes caigan en dos ventanas y al juntarlas
/// vuelvan enteros (`Juntar`).
struct Ventanas {
    pc: Lector,
    microfono: Lector,
    fft: Fft,
    ventana: Vec<f64>,
    pc_ultimos: Vec<f64>,
    mic_ultimos: Vec<f64>,
    hueco: Vec<Complejo>,
    /// La ventana que viene, y la primera que ya no.
    siguiente: u64,
    hasta: u64,
    /// La de ahora: su número y lo que traen el PC y el micrófono, franja a franja.
    k: u64,
    x: Vec<Complejo>,
    d: Vec<Complejo>,
}

impl Ventanas {
    /// Las ventanas de `desde` a `hasta`, sin incluir esta.
    fn new(pistas: &Pistas, desde: u64, hasta: u64) -> std::io::Result<Self> {
        // La ventana `desde` empieza medio salto antes de su mitad: eso se lee ya, como si lo
        // hubiera dejado la anterior.
        let antes = desde.saturating_sub(1) * SALTO as u64;
        let mut ventanas = Self {
            pc: Lector::new(pistas.pc, antes)?,
            microfono: Lector::new(pistas.microfono, antes)?,
            fft: Fft::new(N),
            ventana: ventana(),
            pc_ultimos: vec![0.0; N],
            mic_ultimos: vec![0.0; N],
            hueco: vec![Complejo::CERO; N],
            siguiente: desde,
            hasta,
            k: 0,
            x: vec![Complejo::CERO; BINS],
            d: vec![Complejo::CERO; BINS],
        };
        if desde > 0 {
            ventanas.pc.leer(&mut ventanas.pc_ultimos[SALTO..])?;
            ventanas.microfono.leer(&mut ventanas.mic_ultimos[SALTO..])?;
        }
        Ok(ventanas)
    }

    /// Avanza a la ventana siguiente. `false` cuando ya no quedan.
    fn avanzar(&mut self) -> std::io::Result<bool> {
        if self.siguiente >= self.hasta {
            return Ok(false);
        }
        self.k = self.siguiente;
        self.siguiente += 1;
        self.pc_ultimos.copy_within(SALTO.., 0);
        self.pc.leer(&mut self.pc_ultimos[N - SALTO..])?;
        self.mic_ultimos.copy_within(SALTO.., 0);
        self.microfono.leer(&mut self.mic_ultimos[N - SALTO..])?;
        // Las dos pistas en una sola transformada: el PC como parte real y el micrófono como
        // imaginaria. Como las dos son reales, se separan después sin perder nada, y sale a
        // la mitad de trabajo.
        for (i, hueco) in self.hueco.iter_mut().enumerate() {
            *hueco = Complejo::new(self.pc_ultimos[i] * self.ventana[i], self.mic_ultimos[i] * self.ventana[i]);
        }
        self.fft.directa(&mut self.hueco);
        for k in 0..BINS {
            let a = self.hueco[k];
            let b = self.hueco[(N - k) % N].conj();
            self.x[k] = (a + b).escalar(0.5);
            let resta = a - b;
            self.d[k] = Complejo::new(resta.im * 0.5, -resta.re * 0.5);
        }
        Ok(true)
    }
}

/// La raíz de la ventana de Hann. Analizando y juntando con ella, dos ventanas que se pisan a
/// medias suman uno en cada instante: si no se resta nada, sale lo mismo que entró.
fn ventana() -> Vec<f64> {
    (0..N)
        .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()).sqrt())
        .collect()
}

// --- 1. El retraso ---

/// Las franjas en las que se compara cuándo cambia cada pista, de 300 Hz a 8 kHz y más
/// juntas abajo, que es donde está casi todo lo que suena.
fn bandas(muestras_por_segundo: u32) -> Vec<(usize, usize)> {
    const CUANTAS: usize = 24;
    let por_bin = f64::from(muestras_por_segundo) / N as f64;
    let alto = 8_000.0_f64.min(f64::from(muestras_por_segundo) / 2.0 - por_bin);
    let (desde, hasta) = (300.0_f64.ln(), alto.max(600.0).ln());
    let mut bandas: Vec<(usize, usize)> = (0..CUANTAS)
        .map(|b| {
            let a = (desde + (hasta - desde) * b as f64 / CUANTAS as f64).exp() / por_bin;
            let z = (desde + (hasta - desde) * (b + 1) as f64 / CUANTAS as f64).exp() / por_bin;
            (a.round() as usize, (z.round() as usize).max(a.round() as usize + 1))
        })
        .collect();
    bandas.dedup();
    bandas
}

/// Lo que llevan sumado los trozos de `retraso`.
#[derive(Clone)]
struct Cruces {
    /// Cuánto se parecen los cambios del micrófono a los del PC de `i` ventanas antes.
    cruce: Vec<f64>,
    fuerza_pc: f64,
    fuerza_mic: f64,
}

impl Cruces {
    fn juntar(mut self, otro: Self) -> Self {
        for (a, b) in self.cruce.iter_mut().zip(otro.cruce) {
            *a += b;
        }
        self.fuerza_pc += otro.fuerza_pc;
        self.fuerza_mic += otro.fuerza_mic;
        self
    }
}

/// Cuántas ventanas va el micrófono por detrás del PC, o `None` si no se le parece en ningún
/// retraso: no hay eco, o el PC no sonó.
///
/// No compara las ondas sino **cuándo cambian**: lo que sube o baja cada franja de una
/// ventana a la siguiente, en decibelios. Un golpe de batería, el principio de una palabra,
/// un corte de música: eso llega al micrófono igual de marcado aunque el altavoz y la
/// habitación le cambien el color, y la voz de quien habla no cambia a la vez.
fn retraso(pistas: &Pistas, muestras_por_segundo: u32) -> std::io::Result<Option<usize>> {
    let bandas = bandas(muestras_por_segundo);
    let maximo = (RETRASO_MAXIMO_MS * u64::from(muestras_por_segundo) / 1000 / SALTO as u64) as usize;
    let vacio = Cruces {
        cruce: vec![0.0; maximo + 1],
        fuerza_pc: 0.0,
        fuerza_mic: 0.0,
    };
    let total = pistas
        .trozos()
        .into_par_iter()
        .map(|(desde, hasta)| cruces_de_un_trozo(pistas, &bandas, maximo, desde, hasta))
        .try_reduce(|| vacio.clone(), |a, b| Ok(a.juntar(b)))?;
    if total.fuerza_pc <= 0.0 || total.fuerza_mic <= 0.0 {
        return Ok(None);
    }
    let escala = (total.fuerza_pc * total.fuerza_mic).sqrt();
    let (mejor, parecido) = total
        .cruce
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c / escala))
        .fold((0, f64::MIN), |a, b| if b.1 > a.1 { b } else { a });
    Ok((parecido >= PARECIDO_MINIMO).then_some(mejor))
}

/// Lo que suma un trozo de `retraso`, leyendo antes lo que haga falta para tener los cambios
/// del PC de hasta `maximo` ventanas atrás.
fn cruces_de_un_trozo(
    pistas: &Pistas,
    bandas: &[(usize, usize)],
    maximo: usize,
    desde: u64,
    hasta: u64,
) -> std::io::Result<Cruces> {
    let nb = bandas.len();
    let mut ventanas = Ventanas::new(pistas, desde.saturating_sub(maximo as u64 + 1), hasta)?;
    let nivel = |espectro: &[Complejo], salida: &mut [f64]| {
        for (hueco, &(a, z)) in salida.iter_mut().zip(bandas) {
            let energia: f64 = espectro[a..z].iter().map(|c| c.norma2()).sum();
            *hueco = 10.0 * (energia + 1e-4).log10();
        }
    };
    // Lo que cambió cada franja del PC en las últimas ventanas, en anillo.
    let mut anillo = vec![0.0f64; (maximo + 1) * nb];
    let mut puestos = 0usize;
    let (mut antes_pc, mut antes_mic) = (vec![0.0; nb], vec![0.0; nb]);
    let (mut ahora_pc, mut ahora_mic) = (vec![0.0; nb], vec![0.0; nb]);
    let mut cambio_mic = vec![0.0; nb];
    let mut suma = Cruces {
        cruce: vec![0.0; maximo + 1],
        fuerza_pc: 0.0,
        fuerza_mic: 0.0,
    };
    let mut primera = true;
    while ventanas.avanzar()? {
        nivel(&ventanas.x, &mut ahora_pc);
        nivel(&ventanas.d, &mut ahora_mic);
        if !std::mem::take(&mut primera) {
            // Recortado a ±12 dB: el paso de silencio a sonido es un salto enorme que, sin
            // tope, pesaría más que todo lo demás junto.
            let hueco = puestos % (maximo + 1);
            for b in 0..nb {
                anillo[hueco * nb + b] = (ahora_pc[b] - antes_pc[b]).clamp(-12.0, 12.0);
                cambio_mic[b] = (ahora_mic[b] - antes_mic[b]).clamp(-12.0, 12.0);
            }
            puestos += 1;
            if ventanas.k >= desde {
                let del_pc = &anillo[hueco * nb..(hueco + 1) * nb];
                suma.fuerza_pc += del_pc.iter().map(|c| c * c).sum::<f64>();
                suma.fuerza_mic += cambio_mic.iter().map(|c| c * c).sum::<f64>();
                for atras in 0..puestos.min(maximo + 1) {
                    let h = (puestos - 1 - atras) % (maximo + 1);
                    let del_pc = &anillo[h * nb..(h + 1) * nb];
                    suma.cruce[atras] += del_pc.iter().zip(&cambio_mic).map(|(a, b)| a * b).sum::<f64>();
                }
            }
        }
        std::mem::swap(&mut antes_pc, &mut ahora_pc);
        std::mem::swap(&mut antes_mic, &mut ahora_mic);
    }
    Ok(suma)
}

// --- 2. El camino del altavoz al micrófono ---

/// El camino en cada franja: lo que se multiplica a cada una de las `COLA` ventanas del PC,
/// empezando `base` ventanas atrás, para sacar lo que oyó el micrófono.
type Camino = Vec<[Complejo; COLA]>;

/// Los últimos espectros del PC, el más nuevo en `atras(0)`.
struct Historia {
    espectros: Vec<Vec<Complejo>>,
    siguiente: usize,
}

impl Historia {
    fn new(largo: usize) -> Self {
        Self {
            espectros: vec![vec![Complejo::CERO; BINS]; largo.max(1)],
            siguiente: 0,
        }
    }

    fn meter(&mut self, espectro: &[Complejo]) {
        self.espectros[self.siguiente].copy_from_slice(espectro);
        self.siguiente = (self.siguiente + 1) % self.espectros.len();
    }

    fn atras(&self, cuantas: usize) -> &[Complejo] {
        let largo = self.espectros.len();
        &self.espectros[(self.siguiente + largo - 1 - cuantas % largo) % largo]
    }
}

/// Lo que llevan sumado los trozos de `camino`: cómo se parece el PC a sí mismo `m` ventanas
/// atrás, y cómo se parece el micrófono a cada ventana del camino.
#[derive(Clone)]
struct Parecidos {
    propio: Vec<[Complejo; COLA]>,
    cruzado: Vec<[Complejo; COLA]>,
}

impl Parecidos {
    fn new() -> Self {
        Self {
            propio: vec![[Complejo::CERO; COLA]; BINS],
            cruzado: vec![[Complejo::CERO; COLA]; BINS],
        }
    }

    fn juntar(mut self, otro: Self) -> Self {
        for (a, b) in self.propio.iter_mut().zip(&otro.propio).chain(self.cruzado.iter_mut().zip(&otro.cruzado)) {
            for (x, y) in a.iter_mut().zip(b) {
                *x += *y;
            }
        }
        self
    }
}

/// El camino que mejor explica el micrófono con el PC, por mínimos cuadrados en cada franja.
///
/// Lo que se resuelve es «qué mezcla de las últimas ventanas del PC se parece más a lo que
/// oyó el micrófono». La voz no se parece al PC en nada, así que no empuja la cuenta hacia
/// ningún lado: por eso se puede hablar encima sin que el eco se calcule mal, que es lo que
/// les cuesta a los que lo hacen en directo.
fn camino(pistas: &Pistas, base: usize) -> std::io::Result<Camino> {
    let total = pistas
        .trozos()
        .into_par_iter()
        .map(|(desde, hasta)| parecidos_de_un_trozo(pistas, base, desde, hasta))
        .try_reduce(Parecidos::new, |a, b| Ok(a.juntar(b)))?;
    Ok((0..BINS)
        .map(|k| {
            let mut sistema = [[Complejo::CERO; COLA]; COLA];
            for (i, fila) in sistema.iter_mut().enumerate() {
                for (j, hueco) in fila.iter_mut().enumerate() {
                    *hueco = if i >= j {
                        total.propio[k][i - j]
                    } else {
                        total.propio[k][j - i].conj()
                    };
                }
            }
            // Un poco de prudencia en la diagonal: en una franja casi muda del PC, sin esto el
            // camino saldría enorme por dividir entre casi cero.
            let prudencia = total.propio[k][0].re * 1e-2 + 1e-9;
            for (i, fila) in sistema.iter_mut().enumerate() {
                fila[i].re += prudencia;
            }
            resolver(sistema, total.cruzado[k])
        })
        .collect())
}

fn parecidos_de_un_trozo(pistas: &Pistas, base: usize, desde: u64, hasta: u64) -> std::io::Result<Parecidos> {
    let mut ventanas = Ventanas::new(pistas, desde.saturating_sub((base + COLA) as u64), hasta)?;
    let mut historia = Historia::new(base + COLA);
    let mut suma = Parecidos::new();
    while ventanas.avanzar()? {
        historia.meter(&ventanas.x);
        if ventanas.k < desde {
            continue;
        }
        // Ventana a ventana de la historia y, dentro, franja a franja: buscar cada ventana una
        // vez y no una por franja es lo que deja diez minutos en un par de segundos.
        for m in 0..COLA {
            let (atras, del_camino) = (historia.atras(m), historia.atras(base + m));
            for k in 0..BINS {
                suma.propio[k][m] += ventanas.x[k] * atras[k].conj();
                suma.cruzado[k][m] += ventanas.d[k] * del_camino[k].conj();
            }
        }
    }
    Ok(suma)
}

/// Resuelve `sistema · w = derecha` por eliminación con pivote.
fn resolver(mut a: [[Complejo; COLA]; COLA], mut b: [Complejo; COLA]) -> [Complejo; COLA] {
    for col in 0..COLA {
        let pivote = (col..COLA)
            .max_by(|&i, &j| a[i][col].norma2().total_cmp(&a[j][col].norma2()))
            .unwrap_or(col);
        if a[pivote][col].norma2() < 1e-30 {
            return [Complejo::CERO; COLA];
        }
        a.swap(col, pivote);
        b.swap(col, pivote);
        let inverso = a[col][col].inverso();
        let (arriba, abajo) = a.split_at_mut(col + 1);
        let fila_pivote = &arriba[col];
        for (i, fila) in abajo.iter_mut().enumerate() {
            let factor = fila[col] * inverso;
            for (x, p) in fila[col..].iter_mut().zip(&fila_pivote[col..]) {
                *x = *x - factor * *p;
            }
            let resta = factor * b[col];
            b[col + 1 + i] = b[col + 1 + i] - resta;
        }
    }
    let mut w = [Complejo::CERO; COLA];
    for fila in (0..COLA).rev() {
        let mut suma = b[fila];
        for j in fila + 1..COLA {
            suma = suma - a[fila][j] * w[j];
        }
        w[fila] = suma * a[fila][fila].inverso();
    }
    w
}

// --- 3. Restarlo ---

/// Un trozo ya limpio: sus muestras, listas para el WAV, y su energía antes y después.
struct Limpio {
    bytes: Vec<u8>,
    antes: f64,
    despues: f64,
}

/// Resta el eco y escribe el micrófono limpio en `destino`, trozo a trozo y en orden.
///
/// Los trozos se limpian de tantos en tantos como núcleos haya y se escriben en cuanto está
/// la tanda: así la memoria no pasa de unos megas por núcleo aunque la grabación dure horas.
fn restar(
    pistas: &Pistas,
    base: usize,
    camino: &Camino,
    destino: &Path,
    info: AudioInfo,
) -> std::io::Result<EcoQuitado> {
    let mut escritor = EscritorWav::crear(destino, info)?;
    let canales = usize::from(info.channels);
    let (mut antes, mut despues) = (0.0f64, 0.0f64);
    let trozos = pistas.trozos();
    for tanda in trozos.chunks(rayon::current_num_threads().max(1)) {
        let limpios = tanda
            .par_iter()
            .map(|&(desde, hasta)| limpiar_un_trozo(pistas, base, camino, canales, desde, hasta))
            .collect::<std::io::Result<Vec<_>>>()?;
        for limpio in limpios {
            escritor.escribir(&limpio.bytes);
            antes += limpio.antes;
            despues += limpio.despues;
        }
    }
    let (pico, nivel) = (escritor.pico(), escritor.nivel());
    if escritor.cerrar() != pistas.instantes * 2 * canales as u64 {
        return Err(std::io::Error::other("no se ha podido escribir el micrófono sin eco entero"));
    }
    let bajada = if despues > 0.0 { 10.0 * (antes / despues).log10() } else { 0.0 };
    Ok(EcoQuitado {
        retraso_ms: 0,
        bajada_db: bajada as f32,
        pico,
        nivel,
    })
}

/// Limpia las ventanas de `desde` a `hasta` y devuelve los instantes que les tocan.
///
/// Restar el camino deja un poco de eco, porque ni la habitación ni el micrófono son del todo
/// lineales. Ese resto se apaga franja a franja según cuánto eco se acaba de restar ahí
/// comparado con lo que queda: donde solo había eco, lo que queda es resto y baja hasta el
/// `SUELO`; donde se habla, lo que queda es voz y se deja como está.
fn limpiar_un_trozo(
    pistas: &Pistas,
    base: usize,
    camino: &Camino,
    canales: usize,
    desde: u64,
    hasta: u64,
) -> std::io::Result<Limpio> {
    let empieza = desde.saturating_sub((base + COLA) as u64 + ASENTAR);
    let mut ventanas = Ventanas::new(pistas, empieza, hasta)?;
    let mut historia = Historia::new(base + COLA);
    let mut quedado = vec![0.0f64; BINS];
    let mut restado = vec![0.0f64; BINS];
    let mut eco = vec![Complejo::CERO; BINS];
    let mut limpio = vec![Complejo::CERO; N];
    let mut acumulado = vec![0.0f64; N];
    let mut salida = Limpio {
        bytes: Vec::with_capacity((hasta - desde) as usize * SALTO * canales * 2),
        antes: 0.0,
        despues: 0.0,
    };
    while ventanas.avanzar()? {
        historia.meter(&ventanas.x);
        // Cada ventana de la historia se busca una vez, no una por franja.
        let atras: [&[Complejo]; COLA] = std::array::from_fn(|m| historia.atras(base + m));
        for (k, (eco, pesos)) in eco.iter_mut().zip(camino).enumerate() {
            *eco = Complejo::CERO;
            for (peso, ventana) in pesos.iter().zip(&atras) {
                *eco += *peso * ventana[k];
            }
        }
        let cuenta = ventanas.k >= desde;
        for k in 0..BINS {
            let resto = ventanas.d[k] - eco[k];
            // Medias cortas de cada franja: lo que se restó y lo que queda.
            quedado[k] = 0.6 * quedado[k] + 0.4 * resto.norma2();
            restado[k] = 0.6 * restado[k] + 0.4 * eco[k].norma2();
            let ganancia = (quedado[k] / (quedado[k] + FUERZA * restado[k] + 1e-12)).max(SUELO);
            limpio[k] = resto.escalar(ganancia);
            if k > 0 && k < N / 2 {
                limpio[N - k] = limpio[k].conj();
            }
            if cuenta {
                salida.antes += ventanas.d[k].norma2();
                salida.despues += limpio[k].norma2();
            }
        }
        ventanas.fft.inversa(&mut limpio);
        for (i, muestra) in limpio.iter().enumerate() {
            acumulado[i] += muestra.re * ventanas.ventana[i];
        }
        // La primera mitad ya no recibe más ventanas encima: son los instantes
        // `[(k - 1) * SALTO, k * SALTO)`. Los de antes de `desde` solo servían para que la
        // historia y las medias llegaran llenas.
        let k = ventanas.k;
        if cuenta && k >= 1 {
            let primero = (k - 1) * SALTO as u64;
            let cuantos = (SALTO as u64).min(pistas.instantes.saturating_sub(primero)) as usize;
            for &muestra in &acumulado[..cuantos] {
                let entero = (muestra * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
                for _ in 0..canales {
                    salida.bytes.extend_from_slice(&entero.to_le_bytes());
                }
            }
        }
        acumulado.copy_within(SALTO.., 0);
        acumulado[N - SALTO..].fill(0.0);
    }
    Ok(salida)
}

// --- Números complejos y la transformada, lo justo para esto ---

#[derive(Debug, Clone, Copy, PartialEq)]
struct Complejo {
    re: f64,
    im: f64,
}

impl Complejo {
    const CERO: Self = Self { re: 0.0, im: 0.0 };

    fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    fn norma2(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn escalar(self, f: f64) -> Self {
        Self::new(self.re * f, self.im * f)
    }

    fn inverso(self) -> Self {
        let n = self.norma2();
        Self::new(self.re / n, -self.im / n)
    }
}

impl Add for Complejo {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
}

impl AddAssign for Complejo {
    fn add_assign(&mut self, o: Self) {
        self.re += o.re;
        self.im += o.im;
    }
}

impl Sub for Complejo {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
    }
}

impl Mul for Complejo {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}

/// La transformada rápida de Fourier de toda la vida, para tamaños que son potencia de dos.
///
/// Los giros de cada etapa van seguidos en su propia tabla: con una sola tabla y saltando por
/// ella, la misma cuenta tardaba el doble.
struct Fft {
    orden: Vec<usize>,
    etapas: Vec<Vec<Complejo>>,
}

impl Fft {
    fn new(n: usize) -> Self {
        debug_assert!(n.is_power_of_two() && n >= 2);
        let bits = n.trailing_zeros();
        let orden = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let mut etapas = Vec::new();
        let mut largo = 2;
        while largo <= n {
            etapas.push(
                (0..largo / 2)
                    .map(|j| {
                        let angulo = -2.0 * std::f64::consts::PI * j as f64 / largo as f64;
                        Complejo::new(angulo.cos(), angulo.sin())
                    })
                    .collect(),
            );
            largo *= 2;
        }
        Self { orden, etapas }
    }

    /// En su sitio.
    fn directa(&self, datos: &mut [Complejo]) {
        for i in 0..datos.len() {
            let j = self.orden[i];
            if i < j {
                datos.swap(i, j);
            }
        }
        for giros in &self.etapas {
            let mitad = giros.len();
            for bloque in datos.chunks_exact_mut(2 * mitad) {
                let (a, b) = bloque.split_at_mut(mitad);
                for ((x, y), giro) in a.iter_mut().zip(b.iter_mut()).zip(giros) {
                    let t = *y * *giro;
                    *y = *x - t;
                    *x += t;
                }
            }
        }
    }

    /// La que deshace `directa`, ya dividida entre `n`: la directa de los conjugados,
    /// conjugada.
    fn inversa(&self, datos: &mut [Complejo]) {
        for c in datos.iter_mut() {
            *c = c.conj();
        }
        self.directa(datos);
        let f = 1.0 / datos.len() as f64;
        for c in datos.iter_mut() {
            *c = c.conj().escalar(f);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const HZ: u32 = 48_000;

    /// Un generador de números al azar que da siempre los mismos, para que las pruebas no
    /// cambien de una vuelta a otra.
    struct Azar(u64);

    impl Azar {
        fn siguiente(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
        }
    }

    /// Algo que suena como un programa de la tele: sílabas de 80 a 300 ms con su tono y sus
    /// armónicos, alguna pausa y un poco de ruido, como una voz que no es la de quien graba.
    fn programa(segundos: f64, semilla: u64) -> Vec<f64> {
        let mut azar = Azar(semilla);
        let total = (segundos * f64::from(HZ)) as usize;
        let mut onda = vec![0.0; total];
        let mut i = 0;
        while i < total {
            let largo = ((0.08 + 0.22 * (azar.siguiente() + 1.0) / 2.0) * f64::from(HZ)) as usize;
            let callado = azar.siguiente() < -0.6;
            let tono = 110.0 + 140.0 * (azar.siguiente() + 1.0);
            let fuerza = 0.15 + 0.1 * azar.siguiente();
            for n in 0..largo.min(total - i) {
                if callado {
                    continue;
                }
                let t = n as f64 / f64::from(HZ);
                let envolvente = (std::f64::consts::PI * n as f64 / largo as f64).sin();
                let mut s = 0.0;
                for armonico in 1..12 {
                    s += (2.0 * std::f64::consts::PI * tono * armonico as f64 * t).sin() / armonico as f64;
                }
                onda[i + n] = fuerza * envolvente * (s + 0.3 * azar.siguiente());
            }
            i += largo;
        }
        onda
    }

    /// Lo que le llega al micrófono desde el altavoz: tarde, más bajo, sin graves y con la cola
    /// de la habitación (rebotes al azar que se van apagando en 80 ms).
    fn por_la_habitacion(pc: &[f64], retraso_ms: f64, fuerza: f64) -> Vec<f64> {
        let mut azar = Azar(7);
        let retraso = (retraso_ms * f64::from(HZ) / 1000.0) as usize;
        let mut rebotes = vec![(0usize, 1.0f64)];
        for _ in 0..40 {
            let donde = ((azar.siguiente() + 1.0) / 2.0 * 0.08 * f64::from(HZ)) as usize;
            let apagado = (-(donde as f64) / (0.025 * f64::from(HZ))).exp();
            rebotes.push((donde, 0.5 * apagado * azar.siguiente()));
        }
        let mut oido = vec![0.0; pc.len()];
        for &(donde, peso) in &rebotes {
            for i in retraso + donde..pc.len() {
                oido[i] += fuerza * peso * pc[i - retraso - donde];
            }
        }
        // Un altavoz de portátil no da graves: un filtro de paso alto de un polo.
        let mut anterior = (0.0, 0.0);
        for muestra in oido.iter_mut() {
            let filtrado = 0.97 * (anterior.1 + *muestra - anterior.0);
            anterior = (*muestra, filtrado);
            *muestra = filtrado;
        }
        oido
    }

    fn a_bytes(onda: &[f64]) -> Vec<u8> {
        onda.iter()
            .flat_map(|m| {
                let e = (m * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
                [e.to_le_bytes(), e.to_le_bytes()].concat()
            })
            .collect()
    }

    fn escribir(ruta: &Path, onda: &[f64]) {
        let mut wav = EscritorWav::crear(ruta, AudioInfo { channels: 2, sample_rate: HZ }).unwrap();
        wav.escribir(&a_bytes(onda));
        wav.cerrar();
    }

    fn leer(ruta: &Path) -> Vec<f64> {
        let (_, datos) = super::super::pistas::leer_wav(ruta).expect("el WAV se ha roto");
        datos
            .chunks_exact(4)
            .map(|m| f64::from(i16::from_le_bytes([m[0], m[1]])) / 32_768.0)
            .collect()
    }

    fn carpeta(nombre: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("winshotx-eco-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn energia(onda: &[f64]) -> f64 {
        onda.iter().map(|m| m * m).sum::<f64>() / onda.len().max(1) as f64
    }

    fn db(a: f64, b: f64) -> f64 {
        10.0 * (a / b.max(1e-20)).log10()
    }

    /// El tramo de `desde` a `hasta` segundos.
    fn tramo(onda: &[f64], desde: f64, hasta: f64) -> &[f64] {
        let a = (desde * f64::from(HZ)) as usize;
        let z = ((hasta * f64::from(HZ)) as usize).min(onda.len());
        &onda[a..z]
    }

    /// Graba el micrófono y el PC en una carpeta nueva, quita el eco y devuelve lo que queda.
    fn limpiar(nombre: &str, microfono: &[f64], pc: &[f64]) -> (Option<EcoQuitado>, Vec<f64>) {
        let dir = carpeta(nombre);
        let (ruta_mic, ruta_pc) = (dir.join("microfono.wav"), dir.join("sonido-pc.wav"));
        escribir(&ruta_mic, microfono);
        escribir(&ruta_pc, pc);
        let hecho = quitar_eco_del_microfono(&ruta_mic, &ruta_pc).expect("quitar el eco");
        let limpio = leer(&ruta_mic);
        let _ = std::fs::remove_dir_all(&dir);
        (hecho, limpio)
    }

    /// Lo del 29 de noviembre: la tele por los altavoces del portátil y el micrófono de la
    /// cámara oyéndola 369 ms tarde, sin que nadie hable. Dura más que un `TROZO` para que se
    /// reparta y se vea que las costuras entre trozos no se oyen.
    #[test]
    fn quita_la_tele_que_oyo_el_microfono() {
        let pc = programa(30.0, 1);
        let mut microfono = por_la_habitacion(&pc, 369.0, 0.5);
        let mut azar = Azar(99);
        for m in microfono.iter_mut() {
            *m += 0.0005 * azar.siguiente();
        }
        let (hecho, limpio) = limpiar("tele", &microfono, &pc);
        let hecho = hecho.expect("tenía que encontrar el eco");
        assert!(
            (hecho.retraso_ms as i64 - 369).abs() <= 25,
            "el retraso sale de {} ms y era de 369",
            hecho.retraso_ms
        );
        assert_eq!(limpio.len(), microfono.len(), "el micrófono no puede cambiar de largo");
        // Pasados los dos primeros segundos, la tele tiene que haber bajado 20 dB o más, y
        // también alrededor de cada costura entre trozos.
        let bajada = db(energia(tramo(&microfono, 2.0, 30.0)), energia(tramo(&limpio, 2.0, 30.0)));
        let costura = (TROZO as usize * SALTO) as f64 / f64::from(HZ);
        let en_la_costura = db(
            energia(tramo(&microfono, costura - 0.5, costura + 0.5)),
            energia(tramo(&limpio, costura - 0.5, costura + 0.5)),
        );
        eprintln!(
            "[eco] retraso {} ms, la tele baja {bajada:.1} dB, y {en_la_costura:.1} dB en la costura de los {costura:.1} s",
            hecho.retraso_ms
        );
        assert!(bajada >= 20.0, "la tele solo baja {bajada:.1} dB");
        assert!(en_la_costura >= 18.0, "en la costura solo baja {en_la_costura:.1} dB");
    }

    /// Hablando encima: el eco se va y la voz se queda.
    #[test]
    fn la_voz_se_queda_y_el_eco_se_va() {
        let pc = programa(14.0, 1);
        let eco = por_la_habitacion(&pc, 369.0, 0.5);
        // Quien graba habla de 4 a 7 s y de 10 a 12 s, con otra voz.
        let mut voz = programa(14.0, 2);
        for (i, m) in voz.iter_mut().enumerate() {
            let t = i as f64 / f64::from(HZ);
            if !((4.0..7.0).contains(&t) || (10.0..12.0).contains(&t)) {
                *m = 0.0;
            }
        }
        let microfono: Vec<f64> = eco.iter().zip(&voz).map(|(e, v)| e + v).collect();
        let (hecho, limpio) = limpiar("voz", &microfono, &pc);
        assert!(hecho.is_some(), "tenía que encontrar el eco");

        // Donde solo hay eco, baja.
        let solo_eco = db(energia(tramo(&microfono, 8.0, 10.0)), energia(tramo(&limpio, 8.0, 10.0)));
        // Donde se habla, lo que queda es la voz: se parece a ella y suena casi igual de alto.
        let (v, l) = (tramo(&voz, 4.5, 6.5), tramo(&limpio, 4.5, 6.5));
        let cruce: f64 = v.iter().zip(l).map(|(a, b)| a * b).sum();
        let parecido = cruce / (v.iter().map(|a| a * a).sum::<f64>() * l.iter().map(|b| b * b).sum::<f64>()).sqrt();
        let volumen = db(energia(l), energia(v));
        eprintln!("[eco] solo eco baja {solo_eco:.1} dB; la voz se parece {parecido:.3} y queda a {volumen:+.1} dB");
        assert!(solo_eco >= 18.0, "donde solo hay eco baja {solo_eco:.1} dB");
        assert!(parecido >= 0.9, "la voz queda parecida a {parecido:.3}");
        assert!(volumen.abs() <= 3.0, "la voz cambia de volumen {volumen:+.1} dB");
    }

    /// Con cascos el micrófono no oye el PC: la voz no se toca, byte a byte.
    #[test]
    fn sin_eco_el_microfono_no_se_toca() {
        let pc = programa(8.0, 1);
        let voz = programa(8.0, 2);
        let (hecho, limpio) = limpiar("cascos", &voz, &pc);
        assert_eq!(hecho, None, "no había eco y ha creído que sí");
        let original: Vec<f64> = voz
            .iter()
            .map(|m| (m * 32_768.0).round().clamp(-32_768.0, 32_767.0) / 32_768.0)
            .collect();
        assert_eq!(limpio, original);
    }

    /// Si el PC no sonó, no hay nada que restar.
    #[test]
    fn con_el_pc_callado_no_hace_nada() {
        let voz = programa(6.0, 2);
        let (hecho, _) = limpiar("callado", &voz, &vec![0.0; voz.len()]);
        assert_eq!(hecho, None);
    }

    /// La transformada y la vuelta dejan lo que había, y la ventana a medias suma uno.
    #[test]
    fn la_transformada_va_y_vuelve() {
        let fft = Fft::new(16);
        let original: Vec<Complejo> = (0..16).map(|i| Complejo::new(i as f64, (i * i) as f64 % 7.0)).collect();
        let mut datos = original.clone();
        fft.directa(&mut datos);
        // Contra la cuenta a mano de la transformada, que es lo que dice qué es una.
        for (k, hecho) in datos.iter().enumerate() {
            let mut esperado = Complejo::CERO;
            for (n, x) in original.iter().enumerate() {
                let angulo = -2.0 * std::f64::consts::PI * (k * n) as f64 / 16.0;
                esperado += *x * Complejo::new(angulo.cos(), angulo.sin());
            }
            assert!((hecho.re - esperado.re).abs() < 1e-9 && (hecho.im - esperado.im).abs() < 1e-9);
        }
        fft.inversa(&mut datos);
        for (a, b) in datos.iter().zip(&original) {
            assert!((a.re - b.re).abs() < 1e-9 && (a.im - b.im).abs() < 1e-9);
        }
        let w = ventana();
        for i in 0..SALTO {
            assert!((w[i] * w[i] + w[i + SALTO] * w[i + SALTO] - 1.0).abs() < 1e-12);
        }
    }

    /// Por el camino de la grabación de verdad (`pistas::cerrar_las_dos`): las dos pistas se
    /// escriben como al grabar, y al cerrarlas el micrófono queda sin la tele y con su pico
    /// nuevo, que es el que ve el editor.
    #[test]
    fn al_cerrar_la_grabacion_el_microfono_queda_sin_eco() {
        use super::super::pistas::cerrar_las_dos;
        let dir = carpeta("cerrar");
        let info = AudioInfo { channels: 2, sample_rate: HZ };
        let pc = programa(8.0, 1);
        let microfono = por_la_habitacion(&pc, 369.0, 0.5);
        let mut wav_pc = EscritorWav::crear(&dir.join("sonido-pc.wav"), info).unwrap();
        let mut wav_mic = EscritorWav::crear(&dir.join("microfono.wav"), info).unwrap();
        // A trozos de 10 ms, como llegan al grabar.
        for (trozo_pc, trozo_mic) in a_bytes(&pc).chunks(1_920).zip(a_bytes(&microfono).chunks(1_920)) {
            wav_pc.escribir(trozo_pc);
            wav_mic.escribir(trozo_mic);
        }
        let pico_antes = wav_mic.pico();
        let cerradas = cerrar_las_dos(Some(wav_pc), Some(wav_mic));
        let eco = cerradas.eco.expect("tenía que quitar el eco");
        assert!((eco.retraso_ms as i64 - 369).abs() <= 25, "retraso {} ms", eco.retraso_ms);
        let pico_despues = cerradas.microfono.expect("el micrófono sigue estando");
        assert!(pico_despues < pico_antes / 3, "el pico no baja: {pico_antes} -> {pico_despues}");
        assert!(cerradas.pc.is_some(), "el del PC sigue estando");
        let limpio = leer(&dir.join("microfono.wav"));
        assert_eq!(limpio.len(), microfono.len());
        assert!(!dir.join("microfono.wav.sin-eco").exists(), "se ha quedado el archivo de paso");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lo que se añade al parar una grabación de diez minutos con eco:
    /// `cargo test --release --lib medir_quitar_el_eco -- --ignored --nocapture`
    #[test]
    #[ignore = "medición: en release"]
    fn medir_quitar_el_eco() {
        let pc = programa(600.0, 1);
        let microfono = por_la_habitacion(&pc, 369.0, 0.5);
        let dir = carpeta("medir");
        let (ruta_mic, ruta_pc) = (dir.join("microfono.wav"), dir.join("sonido-pc.wav"));
        escribir(&ruta_mic, &microfono);
        escribir(&ruta_pc, &pc);
        let empezar = std::time::Instant::now();
        let hecho = quitar_eco_del_microfono(&ruta_mic, &ruta_pc).unwrap();
        eprintln!("[eco] diez minutos en {:?}: {hecho:?}", empezar.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Quita el eco de dos pistas de verdad y deja el resultado al lado, para oírlo:
    /// `MICRO=<wav> PC=<wav> cargo test --release --lib quitar_el_eco_de_verdad -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita dos pistas grabadas"]
    fn quitar_el_eco_de_verdad() {
        let (Ok(mic), Ok(pc)) = (std::env::var("MICRO"), std::env::var("PC")) else {
            panic!("faltan MICRO y PC");
        };
        let copia = Path::new(&mic).with_extension("sin-eco.wav");
        std::fs::copy(&mic, &copia).unwrap();
        let empezar = std::time::Instant::now();
        let hecho = quitar_eco_del_microfono(&copia, Path::new(&pc)).unwrap();
        eprintln!("[eco] {hecho:?} en {:?}; mira {}", empezar.elapsed(), copia.display());
    }
}
