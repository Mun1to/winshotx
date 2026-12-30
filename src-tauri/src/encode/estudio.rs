//! Los aros de los clics y la pastilla de los atajos, dibujados **al exportar**.
//!
//! Antes se pintaban sobre los fotogramas mientras se grababa, y eso tenía dos problemas.
//!
//! El primero es que quedaban cocidos: había que decidir antes de grabar si se querían, y
//! si te arrepentías, a grabar otra vez. El segundo aparece con el zoom: un aro cocido se
//! amplía con la imagen, así que al acercarse la cámara salía gordo y borroso. Dibujándolo
//! aquí sale del mismo tamaño y nítido, esté la cámara donde esté.
//!
//! Lo que se guarda al grabar es una lista de puntos y de textos. Todo lo demás es
//! aritmética sobre fotogramas que ya están en disco.

use std::collections::HashMap;

use image::RgbaImage;

use crate::contrato::{Suavizado, TramoEscritura};
use crate::encode::recorte::Recorte;
use crate::encode::zoom::Clic;
use crate::record::{pastilla, realce, teclas::Atajo};

/// Un puntero leido de Windows al grabar, ya cargado del disco.
#[derive(Debug, Clone)]
pub struct PunteroCargado {
    pub id: u32,
    /// El punto caliente, en pixeles de la propia imagen.
    pub caliente: (u32, u32),
    pub imagen: RgbaImage,
}

/// Todo lo que se anoto al grabar, tal como lo necesita el dibujo. Prestado: el
/// exportador lo tiene en la sesion y no hay que copiarlo por fotograma.
pub struct Fuente<'a> {
    pub clics: &'a [Clic],
    pub atajos: &'a [Atajo],
    pub rastro: &'a [(u64, i32, i32)],
    /// La forma del puntero cuando cambio, para dibujarlo a mano si no hay imagen.
    pub formas: &'a [(u64, u8)],
    /// Las imagenes de verdad de los punteros, y cual estaba puesta desde cuando.
    pub punteros: &'a [PunteroCargado],
    pub cambios_puntero: &'a [(u64, u32)],
    /// Cuándo se movió el ratón (ver `movimientos`), para saber cuánto lleva quieto.
    pub movimientos: &'a [u64],
    /// Los ratos en que se escribió, para esconder el puntero mientras tanto (C2).
    pub escritura: &'a [TramoEscritura],
}

impl Fuente<'static> {
    /// Sin nada anotado. Para las pruebas y para una captura fija.
    pub const VACIA: Fuente<'static> = Fuente {
        clics: &[],
        atajos: &[],
        rastro: &[],
        formas: &[],
        punteros: &[],
        cambios_puntero: &[],
        movimientos: &[],
        escritura: &[],
    };
}

/// Lo que se guarda de un fotograma al siguiente para no repetir trabajo: la pastilla
/// dibujada con GDI y los punteros ya escalados al tamanno pedido.
#[derive(Default)]
pub struct Caches {
    pub pastillas: pastilla::Cache,
    punteros: HashMap<(u32, u32), RgbaImage>,
}

/// Qué se dibuja encima. Lo elige quien exporta.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ajustes {
    /// Un aro donde se pulsó.
    pub clics: bool,
    /// Una pastilla abajo con el atajo que se acaba de pulsar.
    pub teclas: bool,
    /// El alto del puntero dibujado, en píxeles del fotograma final. Cero es no dibujarlo.
    ///
    /// Se dibuja aquí en vez de usar el que capturó Windows porque así **se puede hacer
    /// grande sin pixelarlo**: no se amplía una imagen, se dibuja la forma a otra escala.
    pub cursor: f32,
    /// Quitarle al puntero los temblores de la mano (ver `sitio_del_puntero`).
    pub suave: bool,
    /// Esconder el puntero cuando lleva un rato quieto (ver `opacidad_del_puntero`).
    pub esconder: bool,
    /// Cuánto se suaviza, si se eligió (C1). Cuando viene, manda sobre `suave`.
    pub suavizado: Option<Suavizado>,
    /// Esconder el puntero mientras se escribe (ver `opacidad_al_escribir`, C2).
    pub esconder_al_escribir: bool,
    /// Una onda en cada clic, además del aro (ver `onda_en`, C4).
    pub onda: bool,
    /// La estela al moverse, de 0 a 1 (ver `estela_del_puntero`, A4). Cero es apagada.
    pub estela: f32,
}

impl Ajustes {
    pub fn hay_algo(&self) -> bool {
        self.clics || self.teclas || self.cursor > 0.0 || self.onda || self.estela() > 0.0
    }

    /// El suavizado que manda: el elegido, o si no, el del interruptor de antes.
    pub fn suavizado(&self) -> Suavizado {
        self.suavizado
            .unwrap_or(if self.suave { Suavizado::Poco } else { Suavizado::Nada })
    }

    /// La fuerza de la estela, acotada. Un número raro es apagada.
    pub fn estela(&self) -> f32 {
        if self.estela.is_finite() {
            self.estela.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// El alto del puntero que se dibuja si nadie dice otra cosa: un 4 % del alto del video,
/// entre 24 y 64 pixeles. A 1080p son 43, que es lo que se ve bien en un video compartido
/// sin tapar lo que se sennala; el de Windows a ese tamanno mide 32 y se pierde.
pub fn puntero_normal(alto_video: u32) -> f32 {
    (alto_video as f32 * 0.04).clamp(24.0, 64.0).round()
}

/// Lo que se mira hacia atrás y hacia delante para suavizar el puntero: un cuarto de
/// segundo en total. Con menos se siguen viendo los temblores; con más, el puntero corta
/// las curvas y llega redondeado a donde se pulsó.
pub const SUAVE_MS: u64 = 120;

/// Lo que tiene que estar quieto el puntero para empezar a esconderse, y lo que tarda en irse.
pub const QUIETO_MS: u64 = 1_500;
pub const DESVANECE_MS: u64 = 300;

/// Dónde se dibuja el puntero en ese instante, en píxeles de la región grabada.
///
/// Sin `suave`, donde estaba. Con `suave`, la media de donde estuvo un poco antes y un poco
/// después (`SUAVE_MS` a cada lado, cada 8 ms, pesando más lo más cercano): quita los
/// temblores de la mano sin que el puntero vaya por detrás, que es lo que pasa con una
/// media solo hacia atrás. Es lo que hacen Screen Studio y Cap con su «movimiento suave».
///
/// `src/lib/estudio.ts` hace la misma cuenta para la vista previa, con las mismas cifras.
pub fn sitio_del_puntero(rastro: &[(u64, i32, i32)], ms: u64, suave: bool) -> Option<(f32, f32)> {
    media_del_puntero(rastro, ms, if suave { SUAVE_MS } else { 0 })
}

/// Lo que mira `Mucho` hacia cada lado: algo más de medio segundo en total. Se nota como un
/// puntero que flota en vez de ir a tirones, que es lo que se pide cuando se elige «mucho».
pub const MUCHO_MS: u64 = 260;

/// Dónde se dibuja el puntero con el suavizado elegido (C1).
///
/// `Nada` es el ratón tal cual, `Poco` es lo de siempre (`SUAVE_MS`) y `Mucho` mira más lejos.
/// Los dos **se ciñen a los clics**: la ventana nunca es más ancha que lo que falta para el
/// clic más cercano, así que en el instante del clic el puntero está justo donde se pulsó.
/// Sin eso, el aro se abría al lado del puntero, que aún venía de camino. `Poco` no lo hacía
/// hasta la issue #34, y pulsar nada más llegar es lo normal.
///
/// `src/lib/estudio.ts` (`sitioSuavizado`) hace la misma cuenta, con las mismas cifras.
pub fn sitio_con(
    rastro: &[(u64, i32, i32)],
    clics: &[Clic],
    ms: u64,
    suavizado: Suavizado,
) -> Option<(f32, f32)> {
    match suavizado {
        Suavizado::Nada => media_del_puntero(rastro, ms, 0),
        Suavizado::Poco | Suavizado::Mucho => {
            let cerca = clics.iter().map(|c| c.ms.abs_diff(ms)).min().unwrap_or(u64::MAX);
            let ventana = if suavizado == Suavizado::Poco { SUAVE_MS } else { MUCHO_MS };
            media_del_puntero(rastro, ms, ventana.min(cerca))
        }
    }
}

/// La media de donde estuvo el ratón `ventana` antes y después, cada 8 ms, pesando más lo
/// más cercano. Con `ventana` 0, donde estaba.
fn media_del_puntero(rastro: &[(u64, i32, i32)], ms: u64, ventana: u64) -> Option<(f32, f32)> {
    let (x, y) = donde_estaba(rastro, ms)?;
    const PASO: u64 = 8;
    let lado = ventana / PASO;
    if lado == 0 {
        return Some((x, y));
    }
    let (mut sx, mut sy, mut pesos) = (0.0f32, 0.0f32, 0.0f32);
    for k in 0..=2 * lado {
        let Some(t) = (ms + k * PASO).checked_sub(lado * PASO) else {
            continue;
        };
        let Some((px, py)) = donde_estaba(rastro, t) else {
            continue;
        };
        let peso = (lado + 1 - k.abs_diff(lado)) as f32;
        sx += px * peso;
        sy += py * peso;
        pesos += peso;
    }
    Some((sx / pesos, sy / pesos))
}

/// Los instantes en que el ratón cambió de sitio, sacados del rastro una vez por
/// exportación: con ellos, saber cuánto lleva quieto es una búsqueda y no recorrer hacia
/// atrás todo el rato que lleva parado.
pub fn movimientos(rastro: &[(u64, i32, i32)]) -> Vec<u64> {
    let mut salen = Vec::new();
    let mut antes: Option<(i32, i32)> = None;
    for &(t, x, y) in rastro {
        if antes != Some((x, y)) {
            salen.push(t);
            antes = Some((x, y));
        }
    }
    salen
}

/// Lo visible que está el puntero, de 0 a 1.
///
/// Del todo mientras se mueve. Si lleva más de `QUIETO_MS` sin moverse ni pulsar, se va
/// apagando en `DESVANECE_MS`, y vuelve entero en cuanto se mueve. Un clic cuenta como
/// moverse: quien pulsa está señalando algo, y es justo cuando hay que ver el puntero.
pub fn opacidad_del_puntero(movimientos: &[u64], clics: &[Clic], ms: u64) -> f32 {
    let movido = match movimientos.partition_point(|t| *t <= ms) {
        0 => return 1.0,
        i => movimientos[i - 1],
    };
    let pulsado = clics.iter().filter(|c| c.ms <= ms).map(|c| c.ms).max().unwrap_or(0);
    let quieto = ms.saturating_sub(movido.max(pulsado));
    if quieto <= QUIETO_MS {
        1.0
    } else {
        (1.0 - (quieto - QUIETO_MS) as f32 / DESVANECE_MS as f32).max(0.0)
    }
}

/// Lo que tarda el puntero en irse cuando se empieza a escribir, y en volver (C2). Corto: se
/// tiene que ver que se va, no quedarse a medias mirando.
pub const FUNDIDO_ESCRIBIR_MS: u64 = 150;
/// Lo que se queda a la vista tras usar el ratón en mitad de lo escrito, antes de irse otra vez.
pub const VUELVE_MS: u64 = 800;

/// Lo visible que está el puntero según se esté escribiendo o no, de 0 a 1 (C2).
///
/// En cada rato de escritura (`SessionData::escritura`) se va con un fundido corto al
/// empezar, y vuelve con otro al acabar. **Usar el ratón en mitad de lo escrito lo enseña**:
/// un rato de escritura junta las teclas que van a menos de segundo y medio, así que pulsar
/// el campo siguiente cae dentro del rato, y ese clic es justo lo que hay que ver. Con un
/// movimiento o un clic, el puntero entra un poco antes (aquí se sabe lo que viene), se queda
/// `VUELVE_MS` y se vuelve a ir si se sigue escribiendo.
///
/// La misma cuenta que `opacidadAlEscribir` en `src/lib/estudio.ts`.
pub fn opacidad_al_escribir(
    escritura: &[TramoEscritura],
    movimientos: &[u64],
    clics: &[Clic],
    ms: u64,
) -> f32 {
    let f = FUNDIDO_ESCRIBIR_MS as f32;
    let Some(tramo) = escritura
        .iter()
        .find(|t| ms >= t.desde_ms && ms < t.hasta_ms.max(t.desde_ms) + FUNDIDO_ESCRIBIR_MS)
    else {
        return 1.0;
    };
    let (desde, hasta) = (tramo.desde_ms, tramo.hasta_ms.max(tramo.desde_ms));
    let entra = (ms - desde) as f32 / f;
    let sale = if ms > hasta { 1.0 - (ms - hasta) as f32 / f } else { 1.0 };
    let escondido = entra.min(sale).clamp(0.0, 1.0);

    // Lo que lo enseña un gesto en `g`: entra en el fundido de antes, se queda y se va.
    let por_gesto = |g: u64| -> f32 {
        if g < desde || g > hasta {
            return 0.0;
        }
        let v = if ms < g {
            1.0 - (g - ms) as f32 / f
        } else if ms - g <= VUELVE_MS {
            1.0
        } else {
            1.0 - (ms - g - VUELVE_MS) as f32 / f
        };
        v.clamp(0.0, 1.0)
    };
    // El último gesto que no es posterior, y el primero que viene.
    let i = movimientos.partition_point(|t| *t <= ms);
    let mov_antes = i.checked_sub(1).map(|i| movimientos[i]);
    let mov_despues = movimientos.get(i).copied();
    let clic_antes = clics.iter().filter(|c| c.ms <= ms).map(|c| c.ms).max();
    let clic_despues = clics.iter().filter(|c| c.ms > ms).map(|c| c.ms).min();
    let antes = mov_antes.max(clic_antes);
    let despues = match (mov_despues, clic_despues) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let visible = antes.map_or(0.0, por_gesto).max(despues.map_or(0.0, por_gesto));
    1.0 - escondido.min(1.0 - visible)
}

/// Lo que dura la onda de un clic (C4): algo más que el aro, para que se vea salir de él.
pub const ONDA_MS: u64 = 650;

/// La onda de un clic con ese avance (de 0 a 1), en un vídeo de ese alto: su radio, su
/// opacidad y su grosor. Sale de dentro del aro y se abre hasta casi tres veces su tamaño,
/// frenando, mientras se apaga. Las mismas cifras que `ondaEn` en `src/lib/estudio.ts`.
pub fn onda_en(avance: f32, alto_video: u32) -> (f32, f32, f32) {
    let a = avance.clamp(0.0, 1.0);
    let grande = realce::radio_maximo(alto_video);
    let abre = 1.0 - (1.0 - a).powi(3);
    let radio = grande * (0.6 + 2.0 * abre);
    let opacidad = 0.6 * (1.0 - a) * (1.0 - a);
    let grosor = (grande / 7.0).clamp(2.5, 5.5) * 0.7 * (1.0 - 0.5 * a);
    (radio, opacidad, grosor)
}

/// Lo que dura la estela del puntero con la fuerza a tope (A4): dos fotogramas a 30 por
/// segundo. Con más, el puntero deja un rastro que se lee como un fallo y no como velocidad.
pub const ESTELA_MS: u64 = 70;
/// Cuántas copias se pintan detrás del puntero.
pub const COPIAS_ESTELA: u64 = 4;

/// Las copias de la estela del puntero: el instante de cada una y lo opaca que va, de la
/// más vieja a la más nueva. Vacía con la fuerza a cero. Las mismas que `estelaDelPuntero`.
pub fn estela_del_puntero(ms: u64, estela: f32) -> Vec<(u64, f32)> {
    let ventana = (ESTELA_MS as f32 * estela.clamp(0.0, 1.0)).round() as u64;
    if ventana == 0 {
        return Vec::new();
    }
    (1..=COPIAS_ESTELA)
        .rev()
        .filter_map(|k| {
            let t = ms.checked_sub(ventana * k / COPIAS_ESTELA)?;
            Some((t, 0.55 * (1.0 - k as f32 / (COPIAS_ESTELA + 1) as f32)))
        })
        .collect()
}

/// Cuanto dura el apreton del puntero tras un clic: se encoge un poco y vuelve, que es
/// lo que hace que un clic se VEA aunque los aros esten apagados.
pub const PULSANDO_MS: u64 = 140;

/// Lo que mide el puntero en ese instante: mas pequenno mientras dura el apreton del clic.
pub fn alto_del_puntero(alto: f32, clics: &[Clic], ms: u64) -> f32 {
    let pulsando = clics
        .iter()
        .any(|c| ms >= c.ms && ms - c.ms < PULSANDO_MS);
    if pulsando {
        alto * 0.82
    } else {
        alto
    }
}

/// Lleva un punto de la región grabada al fotograma que se va a escribir.
///
/// Por el mismo camino que las anotaciones: cada recorte lo vuelve a medir, y al final se
/// pasa al tamaño de salida. Sin esto, un aro dibujado con el zoom puesto caería donde
/// estaba el clic en la pantalla, no donde está ahora en el cuadro.
///
/// Devuelve `None` si el punto se quedó fuera de algún recorte: un clic que no se ve no
/// tiene aro.
fn colocar(
    x: i32,
    y: i32,
    origen: (u32, u32),
    recortes: &[Recorte],
    destino: (u32, u32),
) -> Option<(i32, i32)> {
    let (mut u, mut v) = (
        x as f32 / origen.0.max(1) as f32,
        y as f32 / origen.1.max(1) as f32,
    );
    for r in recortes {
        let (x1, y1, x2, y2) = (
            r.x1.min(r.x2),
            r.y1.min(r.y2),
            r.x1.max(r.x2),
            r.y1.max(r.y2),
        );
        u = (u - x1) / (x2 - x1).max(f32::EPSILON);
        v = (v - y1) / (y2 - y1).max(f32::EPSILON);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
    }
    Some((
        (u * destino.0 as f32).round() as i32,
        (v * destino.1 as f32).round() as i32,
    ))
}

/// Dibuja sobre el fotograma lo que toque en ese instante.
///
/// `origen` es el tamaño de la región grabada, que es en cuyo sistema están los clics.
/// `recortes` son los que se aplicaron antes de escalar, en orden.
pub fn pintar(
    imagen: &mut RgbaImage,
    ms: u64,
    fuente: &Fuente<'_>,
    origen: (u32, u32),
    recortes: &[Recorte],
    ajustes: &Ajustes,
    caches: &mut Caches,
) {
    let destino = (imagen.width(), imagen.height());
    let Fuente {
        clics,
        atajos,
        rastro,
        formas,
        punteros,
        cambios_puntero,
        movimientos,
        escritura,
    } = *fuente;

    // El puntero va DEBAJO del aro: el aro se abre desde donde se pulsó, y tapar el
    // cursor con él sería tapar justo lo que se está señalando.
    let mut opacidad = if ajustes.esconder {
        opacidad_del_puntero(movimientos, clics, ms)
    } else {
        1.0
    };
    if ajustes.esconder_al_escribir {
        opacidad *= opacidad_al_escribir(escritura, movimientos, clics, ms);
    }
    let suavizado = ajustes.suavizado();
    if ajustes.cursor > 0.0 && opacidad > 0.0 {
        if let Some((fx, fy)) = sitio_con(rastro, clics, ms, suavizado) {
            if let Some((px, py)) = colocar(fx.round() as i32, fy.round() as i32, origen, recortes, destino) {
                let alto = alto_del_puntero(ajustes.cursor, clics, ms);
                // Con la imagen de verdad del puntero si se pudo leer al grabar; si no,
                // la forma dibujada a mano, que es lo que habia antes.
                let leido = puntero_en(cambios_puntero, ms)
                    .and_then(|id| punteros.iter().find(|p| p.id == id));
                let forma = forma_en(formas, ms);
                // La estela va detrás (A4): unas copias del mismo puntero donde estuvo hace
                // nada, cada vez más claras. Quieto, no hay estela.
                for (t, alfa) in estela_del_puntero(ms, ajustes.estela()) {
                    let Some((gx, gy)) = sitio_con(rastro, clics, t, suavizado) else {
                        continue;
                    };
                    let Some((qx, qy)) = colocar(gx.round() as i32, gy.round() as i32, origen, recortes, destino) else {
                        continue;
                    };
                    if (qx - px).abs() + (qy - py).abs() >= 2 {
                        dibujar_puntero(imagen, leido, forma, qx, qy, alto, opacidad * alfa, &mut caches.punteros);
                    }
                }
                dibujar_puntero(imagen, leido, forma, px, py, alto, opacidad, &mut caches.punteros);
            }
        }
    }

    // La onda va debajo del aro: sale de él y se abre por fuera (C4).
    if ajustes.onda {
        for c in clics.iter().filter(|c| ms >= c.ms && ms - c.ms < ONDA_MS) {
            if let Some((x, y)) = colocar(c.x, c.y, origen, recortes, destino) {
                let avance = (ms - c.ms) as f32 / ONDA_MS as f32;
                let (radio, opacidad, grosor) = onda_en(avance, destino.1);
                pintar_onda(imagen, x, y, radio, grosor, opacidad, c.derecho);
            }
        }
    }

    if ajustes.clics {
        // Solo los que todavía se ven: el aro dura menos de medio segundo.
        let visibles: Vec<realce::Clic> = clics
            .iter()
            .filter(|c| ms >= c.ms && ms - c.ms < realce::DURACION_MS)
            .filter_map(|c| {
                colocar(c.x, c.y, origen, recortes, destino).map(|(x, y)| realce::Clic {
                    x,
                    y,
                    ms: c.ms,
                    derecho: c.derecho,
                })
            })
            .collect();
        if !visibles.is_empty() {
            // Los puntos ya vienen en coordenadas del fotograma, así que no hay que
            // restarle ninguna región: eso ya lo hizo `colocar`.
            realce::pintar(imagen, &visibles, 0, 0, ms);
        }
    }

    if ajustes.teclas {
        // El último atajo que sigue vivo. Dos a la vez se taparían el uno al otro.
        if let Some(a) = atajos
            .iter().rfind(|a| ms >= a.ms && ms - a.ms < teclas_duracion())
        {
            let opaca = pastilla::opacidad(ms - a.ms, teclas_duracion());
            if opaca > 0.0 {
                if let Some(dibujo) = caches.pastillas.pastilla(&a.texto) {
                    pastilla::pegar(imagen, dibujo, opaca);
                }
            }
        }
    }
}

/// Pinta el puntero en `(x, y)`: con su imagen leída al grabar si la hay, o la forma.
#[allow(clippy::too_many_arguments)]
fn dibujar_puntero(
    imagen: &mut RgbaImage,
    leido: Option<&PunteroCargado>,
    forma: super::cursor::Forma,
    x: i32,
    y: i32,
    alto: f32,
    opacidad: f32,
    cache: &mut HashMap<(u32, u32), RgbaImage>,
) {
    match leido {
        Some(p) => pegar_puntero(imagen, p, x, y, alto, opacidad, cache),
        None => super::cursor::pintar_forma_con(imagen, x, y, alto, forma, opacidad),
    }
}

/// Una circunferencia de color, sin relleno y con el borde suavizado: la onda de un clic.
/// El color es el del aro, azul con el izquierdo y ámbar con el derecho.
fn pintar_onda(imagen: &mut RgbaImage, cx: i32, cy: i32, radio: f32, grosor: f32, opacidad: f32, derecho: bool) {
    if opacidad <= 0.0 || radio <= 0.0 {
        return;
    }
    let (ancho, alto) = imagen.dimensions();
    let medio = grosor.max(1.0) / 2.0;
    let borde = radio + medio + 1.0;
    let x0 = (cx as f32 - borde).floor().max(0.0) as u32;
    let y0 = (cy as f32 - borde).floor().max(0.0) as u32;
    let x1 = ((cx as f32 + borde).ceil() as i64).clamp(0, ancho as i64) as u32;
    let y1 = ((cy as f32 + borde).ceil() as i64).clamp(0, alto as i64) as u32;
    let color = if derecho { [255u8, 176, 32] } else { [10u8, 155, 255] };
    // Lo de dentro del aro no se toca: solo se recorre la corona.
    let dentro = (radio - medio - 1.0).max(0.0);
    let dentro2 = dentro * dentro;
    for y in y0..y1 {
        let dy = y as f32 - cy as f32;
        for x in x0..x1 {
            let dx = x as f32 - cx as f32;
            let d2 = dx * dx + dy * dy;
            if d2 < dentro2 {
                continue;
            }
            let cerca = 1.0 - ((d2.sqrt() - radio).abs() / medio).min(1.0);
            let alfa = cerca * opacidad;
            if alfa <= 0.0 {
                continue;
            }
            let pixel = imagen.get_pixel_mut(x, y);
            for (canal, nuevo) in pixel.0.iter_mut().zip(color).take(3) {
                *canal = (*canal as f32 * (1.0 - alfa) + nuevo as f32 * alfa).round() as u8;
            }
        }
    }
}

fn teclas_duracion() -> u64 {
    crate::record::teclas::DURACION_MS
}

/// Qué puntero leído estaba puesto en ese instante, o `None` si ninguno (grabaciones de
/// antes) o si el que había no se pudo leer (`u32::MAX`).
pub fn puntero_en(cambios: &[(u64, u32)], ms: u64) -> Option<u32> {
    let i = cambios.partition_point(|(t, _)| *t <= ms);
    match i {
        0 => None,
        i => Some(cambios[i - 1].1).filter(|id| *id != u32::MAX),
    }
}

/// Pega la imagen del puntero, escalada a ese alto, con su punto caliente en `(x, y)`.
///
/// La escalada se guarda por `(puntero, alto)`: se pide la misma treinta veces por
/// segundo y escalar un cursor de 32 píxeles cuesta más que pegarlo.
fn pegar_puntero(
    imagen: &mut RgbaImage,
    p: &PunteroCargado,
    x: i32,
    y: i32,
    alto: f32,
    opacidad: f32,
    cache: &mut HashMap<(u32, u32), RgbaImage>,
) {
    if alto < 4.0 {
        return;
    }
    let (ow, oh) = p.imagen.dimensions();
    if ow == 0 || oh == 0 {
        return;
    }
    let alto_px = alto.round().max(4.0) as u32;
    let escala = alto_px as f32 / oh as f32;
    let ancho_px = ((ow as f32 * escala).round() as u32).max(1);
    let sprite = cache
        .entry((p.id, alto_px))
        .or_insert_with(|| super::escalar::a_medida(&p.imagen, ancho_px, alto_px));
    let x0 = x - (p.caliente.0 as f32 * escala).round() as i32;
    let y0 = y - (p.caliente.1 as f32 * escala).round() as i32;
    let (ancho, alto_img) = imagen.dimensions();
    for (sy, fila) in sprite.rows().enumerate() {
        let dy = y0 + sy as i32;
        if dy < 0 || dy >= alto_img as i32 {
            continue;
        }
        for (sx, pixel) in fila.enumerate() {
            let dx = x0 + sx as i32;
            if dx < 0 || dx >= ancho as i32 {
                continue;
            }
            let alfa = pixel.0[3] as f32 / 255.0 * opacidad;
            if alfa <= 0.0 {
                continue;
            }
            let destino = imagen.get_pixel_mut(dx as u32, dy as u32);
            for i in 0..3 {
                destino.0[i] =
                    (destino.0[i] as f32 * (1.0 - alfa) + pixel.0[i] as f32 * alfa).round() as u8;
            }
        }
    }
}

/// Qué forma tenía el puntero en ese instante: el último cambio que no es posterior.
/// Sin nada anotado (las grabaciones de antes), la flecha.
pub fn forma_en(formas: &[(u64, u8)], ms: u64) -> super::cursor::Forma {
    let i = formas.partition_point(|(t, _)| *t <= ms);
    match i {
        0 => super::cursor::Forma::Flecha,
        i => super::cursor::Forma::desde(formas[i - 1].1),
    }
}

/// Lo más separadas que pueden estar dos anotaciones para que lo de en medio sea un movimiento.
/// Más que eso es que nadie miró el ratón (o, en Wayland, que no se movió).
pub const HUECO_MS: u64 = 80;

/// Dónde estaba el ratón en ese instante, según el rastro anotado al grabar.
///
/// Entre dos anotaciones seguidas, lo que le toca del camino de una a otra (issue #34). Se
/// cogía la última que no fuera posterior, y como se miran cada 16 ms, el puntero iba hasta
/// 16 ms por detrás de la pantalla y a saltos: 60 anotaciones y 60 fotogramas por segundo no
/// caen a la vez, y cada poco uno repetía sitio y el siguiente daba el doble.
///
/// Con una búsqueda binaria porque esto se pregunta una vez por cada fotograma exportado.
pub fn donde_estaba(rastro: &[(u64, i32, i32)], ms: u64) -> Option<(f32, f32)> {
    let i = rastro.partition_point(|(t, _, _)| *t <= ms).checked_sub(1)?;
    let (t, x, y) = rastro[i];
    let (x, y) = (x as f32, y as f32);
    match rastro.get(i + 1) {
        Some(&(t2, x2, y2)) if t2 - t <= HUECO_MS => {
            let parte = (ms - t) as f32 / (t2 - t) as f32;
            Some((x + (x2 as f32 - x) * parte, y + (y2 as f32 - y) * parte))
        }
        _ => Some((x, y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entera() -> Vec<Recorte> {
        Vec::new()
    }

    fn mitad_derecha() -> Vec<Recorte> {
        vec![Recorte {
            x1: 0.5,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        }]
    }

    #[test]
    fn sin_recortes_ni_escalado_el_punto_se_queda_donde_estaba() {
        let p = colocar(100, 50, (400, 300), &entera(), (400, 300));
        assert_eq!(p, Some((100, 50)));
    }

    #[test]
    fn al_exportar_al_doble_el_punto_va_al_doble() {
        // El fotograma se escala, y el aro tiene que seguir encima de lo que se pulso.
        let p = colocar(100, 50, (400, 300), &entera(), (800, 600));
        assert_eq!(p, Some((200, 100)));
    }

    #[test]
    fn con_un_recorte_el_punto_se_mide_sobre_el_trozo() {
        // El clic en 300 de una captura de 400 es el 100 de la mitad derecha.
        let p = colocar(300, 150, (400, 300), &mitad_derecha(), (200, 300));
        assert_eq!(p, Some((100, 150)));
    }

    #[test]
    fn un_punto_que_se_quedo_fuera_no_se_dibuja() {
        // Un clic que no se ve no tiene aro. Pegarlo al borde lo pondria donde nadie pulso.
        assert_eq!(colocar(20, 150, (400, 300), &mitad_derecha(), (200, 300)), None);
    }

    #[test]
    fn los_recortes_se_encadenan_igual_que_al_recortar_la_imagen() {
        // El del usuario y despues el de la camara del zoom, que se mide sobre el primero.
        let camara = Recorte {
            x1: 0.0,
            y1: 0.0,
            x2: 0.5,
            y2: 1.0,
        };
        let mut recortes = mitad_derecha();
        recortes.push(camara);
        // El clic en 250 cae en el 50 de la mitad derecha, que es el 50 de su mitad
        // izquierda: justo el centro de un trozo de 100 de ancho.
        let p = colocar(250, 150, (400, 300), &recortes, (100, 300));
        assert_eq!(p, Some((50, 150)));
    }

    #[test]
    fn un_aro_solo_se_dibuja_mientras_dura() {
        let clic = Clic {
            ms: 1000,
            x: 200,
            y: 150,
            derecho: false,
        };
        let ajustes = Ajustes {
            clics: true,
            teclas: false,
            cursor: 0.0,
            ..Ajustes::default()
        };
        let mut cache = Caches::default();
        let mut tocado = |ms: u64| {
            let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
            pintar(
                &mut imagen,
                ms,
                &Fuente {
                    clics: std::slice::from_ref(&clic),
                    ..Fuente::VACIA
                },
                (400, 300),
                &entera(),
                &ajustes,
                &mut cache,
            );
            imagen.pixels().any(|p| p.0 != [0, 0, 0, 255])
        };
        assert!(tocado(1000), "en el momento del clic tendria que verse");
        assert!(
            !tocado(1000 + realce::DURACION_MS + 1),
            "medio segundo despues ya no tendria que quedar nada"
        );
        assert!(!tocado(500), "antes del clic no puede haber aro");
    }

    #[test]
    fn el_puntero_puesto_es_el_del_ultimo_cambio_y_el_ilegible_no_cuenta() {
        assert_eq!(puntero_en(&[], 500), None);
        let cambios = [(100, 0), (900, u32::MAX), (1500, 1)];
        assert_eq!(puntero_en(&cambios, 50), None, "antes del primer cambio");
        assert_eq!(puntero_en(&cambios, 100), Some(0));
        assert_eq!(puntero_en(&cambios, 899), Some(0));
        assert_eq!(puntero_en(&cambios, 900), None, "uno que no se pudo leer: la flecha");
        assert_eq!(puntero_en(&cambios, 5000), Some(1));
    }

    /// El puntero leido se pega con su imagen, escalado al alto pedido y con el punto
    /// caliente donde estaba el raton: un cursor de 4x4 rojo con el punto caliente en su
    /// esquina de abajo a la derecha, pedido a 8 de alto, tiene que quedar ENCIMA y a la
    /// IZQUIERDA del punto, y del doble de tamanno.
    #[test]
    fn el_puntero_leido_se_pega_con_su_imagen_y_su_punto_caliente() {
        let mut sprite = RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        // Una esquina transparente, para comprobar que la transparencia se respeta.
        sprite.put_pixel(0, 0, image::Rgba([255, 0, 0, 0]));
        let punteros = [PunteroCargado {
            id: 0,
            caliente: (4, 4),
            imagen: sprite,
        }];
        let cambios = [(0u64, 0u32)];
        let rastro = [(0u64, 100i32, 100i32)];
        let fuente = Fuente {
            rastro: &rastro,
            punteros: &punteros,
            cambios_puntero: &cambios,
            ..Fuente::VACIA
        };
        let ajustes = Ajustes {
            clics: false,
            teclas: false,
            cursor: 8.0,
            ..Ajustes::default()
        };
        let mut caches = Caches::default();
        let fondo = image::Rgba([0, 0, 0, 255]);
        let mut imagen = RgbaImage::from_pixel(200, 200, fondo);
        pintar(&mut imagen, 0, &fuente, (200, 200), &[], &ajustes, &mut caches);
        // Del punto hacia arriba y a la izquierda hay rojo...
        assert_eq!(imagen.get_pixel(96, 96).0[0], 255, "el sprite tiene que caer a la izquierda y arriba");
        assert_eq!(imagen.get_pixel(99, 99).0[0], 255);
        // ...y a la derecha o abajo del punto caliente no hay nada.
        assert_eq!(*imagen.get_pixel(101, 101), fondo);
        assert_eq!(*imagen.get_pixel(100, 90), fondo);
        // Y la esquina transparente sigue siendo fondo.
        assert_eq!(*imagen.get_pixel(92, 92), fondo, "la transparencia no se respeta");
    }

    #[test]
    fn la_forma_es_la_del_ultimo_cambio_y_sin_nada_la_flecha() {
        use super::super::cursor::Forma;
        assert_eq!(forma_en(&[], 500), Forma::Flecha);
        let formas = [(100, Forma::Texto as u8), (900, Forma::Mano as u8)];
        assert_eq!(forma_en(&formas, 50), Forma::Flecha, "antes del primer cambio");
        assert_eq!(forma_en(&formas, 100), Forma::Texto);
        assert_eq!(forma_en(&formas, 899), Forma::Texto);
        assert_eq!(forma_en(&formas, 900), Forma::Mano);
        assert_eq!(forma_en(&formas, 5000), Forma::Mano);
    }

    #[test]
    fn el_puntero_se_encoge_mientras_dura_el_clic() {
        let clic = Clic {
            ms: 1000,
            x: 200,
            y: 150,
            derecho: false,
        };
        let clics = std::slice::from_ref(&clic);
        assert_eq!(alto_del_puntero(40.0, clics, 500), 40.0, "antes del clic, entero");
        assert!(alto_del_puntero(40.0, clics, 1000) < 40.0, "al pulsar se encoge");
        assert!(alto_del_puntero(40.0, clics, 1000 + PULSANDO_MS / 2) < 40.0);
        assert_eq!(
            alto_del_puntero(40.0, clics, 1000 + PULSANDO_MS),
            40.0,
            "y vuelve a su tamanno en cuanto pasa el apreton"
        );
    }

    #[test]
    fn el_puntero_normal_crece_con_el_video_pero_con_tope() {
        assert_eq!(puntero_normal(1080), 43.0);
        assert_eq!(puntero_normal(400), 24.0, "en un video pequenno no baja de 24");
        assert_eq!(puntero_normal(4320), 64.0, "y en uno enorme no pasa de 64");
    }

    #[test]
    fn apagado_no_dibuja_nada() {
        let clic = Clic {
            ms: 1000,
            x: 200,
            y: 150,
            derecho: false,
        };
        let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
        let mut cache = Caches::default();
        pintar(
            &mut imagen,
            1000,
            &Fuente {
                clics: std::slice::from_ref(&clic),
                ..Fuente::VACIA
            },
            (400, 300),
            &entera(),
            &Ajustes::default(),
            &mut cache,
        );
        assert!(imagen.pixels().all(|p| p.0 == [0, 0, 0, 255]));
    }

    #[test]
    fn el_aro_no_se_agranda_con_el_zoom() {
        // Es la razon de dibujarlo aqui y no al grabar: cocido, la camara lo ampliaba y
        // salia gordo y borroso. Dibujado ahora, mide lo mismo con zoom y sin el.
        let clic = Clic {
            ms: 1000,
            x: 200,
            y: 150,
            derecho: false,
        };
        let ajustes = Ajustes {
            clics: true,
            teclas: false,
            cursor: 0.0,
            ..Ajustes::default()
        };
        let mut cache = Caches::default();
        let mut cuantos = |recortes: &[Recorte]| {
            let mut imagen = RgbaImage::from_pixel(400, 300, image::Rgba([0, 0, 0, 255]));
            pintar(
                &mut imagen,
                1000,
                &Fuente {
                    clics: std::slice::from_ref(&clic),
                    ..Fuente::VACIA
                },
                (400, 300),
                recortes,
                &ajustes,
                &mut cache,
            );
            imagen.pixels().filter(|p| p.0 != [0, 0, 0, 255]).count()
        };
        let sin_zoom = cuantos(&entera());
        let con_zoom = cuantos(&[Recorte {
            x1: 0.25,
            y1: 0.25,
            x2: 0.75,
            y2: 0.75,
        }]);
        assert_eq!(
            sin_zoom, con_zoom,
            "el aro cambia de tamanno con la camara: {sin_zoom} vs {con_zoom}"
        );
    }

    /// Cuanto cuesta vestir un fotograma, que es lo que se paga en CADA uno al exportar.
    ///
    /// Munir, el 27 de agosto de 2026: «por que tarda tanto en guardar el video?». La
    /// exportacion de un minuto son mil ochocientos fotogramas, asi que un milisegundo de
    /// mas por fotograma son dos segundos de espera mirando una barra.
    #[test]
    #[ignore]
    fn medir_lo_que_cuesta_vestir_un_fotograma() {
        use std::time::Instant;

        let fotogramas = 1800usize;
        // Un rastro de raton de un minuto a 30 fps, que es lo que se anota al grabar.
        let rastro: Vec<(u64, i32, i32)> = (0..fotogramas as u64)
            .map(|i| (i * 33, 200 + (i % 400) as i32, 150 + (i % 300) as i32))
            .collect();
        let clics: Vec<Clic> = (0..30)
            .map(|i| Clic {
                ms: i * 2000,
                x: 300,
                y: 200,
                derecho: false,
            })
            .collect();
        let ajustes = Ajustes {
            clics: true,
            teclas: false,
            cursor: 40.0,
            ..Ajustes::default()
        };
        let mut cache = Caches::default();
        let mut imagen = RgbaImage::from_pixel(1280, 800, image::Rgba([30, 30, 30, 255]));

        let t = Instant::now();
        for f in 0..fotogramas {
            pintar(
                &mut imagen,
                f as u64 * 33,
                &Fuente {
                    clics: &clics,
                    rastro: &rastro,
                    ..Fuente::VACIA
                },
                (1280, 800),
                &[],
                &ajustes,
                &mut cache,
            );
        }
        let vestir = t.elapsed();

        // Y lo que cuesta preguntar donde mira la camara, que es lo otro que se hace en
        // cada fotograma.
        let za = super::super::zoom::Ajustes::default();
        let zclics: Vec<super::super::zoom::Clic> = clics.clone();
        let tramos = super::super::zoom::tramos(&zclics, &za);
        let t = Instant::now();
        for f in 0..fotogramas {
            let _ = super::super::zoom::siguiendo(&tramos, &rastro, f as u64 * 33, 1280, 800, &za);
        }
        let camara = t.elapsed();

        eprintln!(
            "[estudio] {fotogramas} fotogramas: vestir {:?} ({:.3} ms/fotograma), camara {:?} ({:.3} ms/fotograma)",
            vestir,
            vestir.as_secs_f64() * 1000.0 / fotogramas as f64,
            camara,
            camara.as_secs_f64() * 1000.0 / fotogramas as f64,
        );
    }

    /// Lo que cuesta ESCALAR un fotograma, que es lo que el zoom obliga a hacer.
    ///
    /// Sin zoom, un fotograma que ya mide lo que se pide no se escala: pasa tal cual. Con
    /// zoom, cada fotograma se recorta a un trozo y hay que estirarlo al tamanno final, o
    /// sea que aparece un escalado que antes no existia. Aqui se mide cuanto cuesta con
    /// cada filtro, para elegir con datos y no a ojo.
    #[test]
    #[ignore]
    fn medir_lo_que_cuesta_escalar_un_fotograma() {
        use image::imageops::FilterType;
        use std::time::Instant;

        let trozo = RgbaImage::from_fn(640, 400, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
        });
        for (nombre, filtro) in [
            ("Lanczos3", FilterType::Lanczos3),
            ("CatmullRom", FilterType::CatmullRom),
            ("Triangle", FilterType::Triangle),
            ("Nearest", FilterType::Nearest),
        ] {
            let t = Instant::now();
            let veces = 20;
            for _ in 0..veces {
                let _ = image::imageops::resize(&trozo, 1280, 800, filtro);
            }
            let cada = t.elapsed().as_secs_f64() * 1000.0 / veces as f64;
            eprintln!("[escalar] 640x400 -> 1280x800 con {nombre}: {cada:.1} ms por fotograma");
        }
    }

    /// Lo que tarda de verdad una exportacion, con zoom y sin el.
    ///
    /// Las dos medidas de arriba miden piezas. Esta mide lo que espera el usuario mirando
    /// la barra, que es lo unico que le importa.
    #[test]
    #[ignore]
    fn medir_una_exportacion_entera() {
        use image::imageops::FilterType;
        use std::time::Instant;

        let fotogramas = 300usize;
        let fuente = RgbaImage::from_fn(1280, 800, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
        });

        // Sin zoom: el fotograma ya mide lo que se pide, asi que no se escala.
        let t = Instant::now();
        for _ in 0..fotogramas {
            let salida = fuente.clone();
            std::hint::black_box(salida);
        }
        let sin = t.elapsed();

        // Con zoom: cada fotograma se recorta a un trozo y se estira al tamanno final.
        // Por el camino de verdad, que es el que usa el exportador.
        let t = Instant::now();
        for i in 0..fotogramas {
            let x = (i % 200) as u32;
            let trozo = image::imageops::crop_imm(&fuente, x, 0, 640, 400).to_image();
            let salida = super::super::escalar::ampliar(&trozo, 1280, 800);
            std::hint::black_box(salida);
        }
        let con = t.elapsed();

        // Y lo que costaba antes, para que la diferencia quede escrita.
        let t = Instant::now();
        for i in 0..30 {
            let x = (i % 200) as u32;
            let trozo = image::imageops::crop_imm(&fuente, x, 0, 640, 400).to_image();
            std::hint::black_box(image::imageops::resize(&trozo, 1280, 800, FilterType::Lanczos3));
        }
        let antes = t.elapsed().as_secs_f64() * 1000.0 / 30.0;
        eprintln!("[exportar] con `image`, lo de antes: {antes:.0} ms/fotograma");

        eprintln!(
            "[exportar] {fotogramas} fotogramas de 1280x800: sin zoom {:?}, con zoom {:?} ({:.0} ms/fotograma)",
            sin,
            con,
            con.as_secs_f64() * 1000.0 / fotogramas as f64
        );
    }

    /// Exporta unos fotogramas de una grabacion DE VERDAD, con el zoom y el estudio puestos.
    ///
    /// Todo lo demas prueba piezas con imagenes inventadas. Esto abre una sesion que dejo
    /// una grabacion real, le aplica lo mismo que aplicaria el exportador, y deja los PNG
    /// en el temporal para mirarlos. Es la unica forma de ver si el zoom se acerca a donde
    /// tiene que acercarse, porque eso no lo dice ningun `assert`.
    ///
    /// Se le pasa la carpeta de la sesion por variable de entorno:
    ///
    /// ```text
    /// SESION=<carpeta> cargo test --release --lib ver_una_grabacion_de_verdad -- --ignored
    /// ```
    #[test]
    #[ignore]
    fn ver_una_grabacion_de_verdad() {
        use crate::encode::{escalar, zoom};
        use crate::record::{self, SessionData};

        let Ok(carpeta) = std::env::var("SESION") else {
            eprintln!("[ver] falta SESION=<carpeta de la sesion>");
            return;
        };
        let carpeta = std::path::PathBuf::from(carpeta);
        let crudo = std::fs::read_to_string(carpeta.join("session.json")).unwrap();
        let mut sesion: SessionData = serde_json::from_str(&crudo).unwrap();
        // El json guarda la carpeta de donde se grabo; aqui manda donde esta ahora.
        sesion.dir = carpeta.clone();

        eprintln!(
            "[ver] {} fotogramas, {} clics, {} teclas, {} posiciones de raton, region {}x{}",
            sesion.frames.len(),
            sesion.clics.len(),
            sesion.teclas.len(),
            sesion.cursor.len(),
            sesion.width,
            sesion.height
        );

        let za = zoom::Ajustes {
            escala: 2.0,
            ..zoom::Ajustes::default()
        };
        let tramos = zoom::tramos(&sesion.clics, &za);
        eprintln!("[ver] tramos de zoom: {tramos:?}");

        let ajustes = Ajustes {
            clics: true,
            teclas: true,
            cursor: 44.0,
            ..Ajustes::default()
        };
        let mut cache = Caches::default();
        let destino = std::env::temp_dir().join("winshotx-ver-zoom");
        let _ = std::fs::remove_dir_all(&destino);
        std::fs::create_dir_all(&destino).unwrap();

        // Seis momentos repartidos por el primer tramo de zoom, para ver el acercamiento.
        let momentos: Vec<u64> = match tramos.first() {
            Some(t) => (0..6)
                .map(|i| t.desde_ms + (t.hasta_ms - t.desde_ms) * i / 5)
                .collect(),
            None => (0..6).map(|i| i * 1000).collect(),
        };

        for (n, ms) in momentos.iter().enumerate() {
            // El fotograma que toca en ese instante.
            let indice = sesion
                .frames
                .iter()
                .position(|f| f.timestamp_ms >= *ms)
                .unwrap_or(0);
            let imagen = record::read_frame(&sesion, indice).unwrap();
            let camara = zoom::siguiendo(&tramos, &sesion.cursor, *ms, sesion.width, sesion.height, &za);
            let recortes: Vec<Recorte> = if camara.escala > 1.001 {
                vec![camara.como_recorte(sesion.width, sesion.height)]
            } else {
                Vec::new()
            };
            let trozo = match recortes.first() {
                Some(r) => r.aplicar(&imagen),
                None => imagen,
            };
            let mut salida = escalar::ampliar(&trozo, sesion.width, sesion.height);
            pintar(
                &mut salida,
                *ms,
                &Fuente {
                    clics: &sesion.clics,
                    atajos: &sesion.teclas,
                    rastro: &sesion.cursor,
                    formas: &sesion.formas,
                    punteros: &[],
                    cambios_puntero: &sesion.cambios_puntero,
                    movimientos: &[],
                    escritura: &sesion.escritura,
                },
                (sesion.width, sesion.height),
                &recortes,
                &ajustes,
                &mut cache,
            );
            let ruta = destino.join(format!("{n}-{ms}ms-x{:.2}.png", camara.escala));
            salida.save(&ruta).unwrap();
            eprintln!("[ver] {ms} ms, escala {:.2} -> {}", camara.escala, ruta.display());
        }
        eprintln!("[ver] mira la carpeta {}", destino.display());
    }
}

/// El puntero suave y el que se esconde. Las cifras son las mismas que comprueba
/// `src/lib/estudio.test.ts`: la vista previa y el archivo tienen que dar lo mismo.
#[cfg(test)]
mod puntero_de_estudio {
    use super::*;

    /// Un salto de x = 0 a x = 100 justo a los 100 ms.
    const SALTO: [(u64, i32, i32); 2] = [(0, 0, 0), (100, 100, 0)];

    #[test]
    fn entre_dos_anotaciones_el_raton_va_de_camino() {
        let rastro = [(0, 10, 10), (16, 42, 10), (32, 42, 30), (900, 500, 500)];
        assert_eq!(donde_estaba(&rastro, 0), Some((10.0, 10.0)));
        assert_eq!(donde_estaba(&rastro, 8), Some((26.0, 10.0)));
        assert_eq!(donde_estaba(&rastro, 24), Some((42.0, 20.0)));
        // Un hueco de casi un segundo no es un camino: se queda donde estaba, y salta.
        assert_eq!(donde_estaba(&rastro, 600), Some((42.0, 30.0)));
        assert_eq!(donde_estaba(&rastro, 2_000), Some((500.0, 500.0)));
        assert_eq!(donde_estaba(&[(5, 1, 1)], 4), None);
    }

    /// A 60 por segundo, con el raton mirado cada 16 ms, un movimiento seguido tiene que
    /// avanzar lo mismo en cada fotograma. Cogiendo la ultima anotacion, uno de cada tantos
    /// avanzaba el doble que los demas.
    #[test]
    fn un_movimiento_seguido_avanza_igual_en_cada_fotograma() {
        let rastro: Vec<(u64, i32, i32)> = (0..70).map(|i| (i * 16, i as i32 * 32, 0)).collect();
        let sitios: Vec<f32> = (0..60).map(|i| donde_estaba(&rastro, i * 50 / 3).unwrap().0).collect();
        for paso in sitios.windows(2).map(|p| p[1] - p[0]) {
            assert!((30.0..=36.0).contains(&paso), "avanza {paso}");
        }
    }

    /// Issue #34: con «poco», pulsar nada mas llegar abria el aro al lado del puntero.
    #[test]
    fn en_el_clic_el_puntero_esta_donde_se_pulso_tambien_con_poco() {
        // 200 ms de viaje de 0 a 400, y el clic en el instante de llegar.
        let rastro: Vec<(u64, i32, i32)> = (0..60).map(|i| (i * 16, (i as i32 * 32).min(400), 0)).collect();
        let clic = Clic { ms: 208, x: 400, y: 0, derecho: false };
        for suavizado in [Suavizado::Poco, Suavizado::Mucho] {
            let (x, _) = sitio_con(&rastro, &[clic.clone()], 208, suavizado).unwrap();
            assert_eq!(x, 400.0, "{suavizado:?}");
        }
        assert!(sitio_con(&rastro, &[], 208, Suavizado::Poco).unwrap().0 < 385.0, "la prueba no distingue");
    }

    #[test]
    fn sin_suavizar_esta_donde_estaba() {
        assert_eq!(sitio_del_puntero(&SALTO, 100, false), Some((100.0, 0.0)));
        assert_eq!(sitio_del_puntero(&SALTO, 99, false), Some((0.0, 0.0)));
    }

    #[test]
    fn suavizado_un_salto_se_reparte_en_el_tiempo() {
        let (x, y) = sitio_del_puntero(&SALTO, 100, true).unwrap();
        assert!((x - 54.4).abs() < 1e-3, "{x}");
        assert_eq!(y, 0.0);
        // Un cuarto de segundo despues ya ha llegado del todo.
        assert_eq!(sitio_del_puntero(&SALTO, 230, true), Some((100.0, 0.0)));
    }

    #[test]
    fn suavizado_no_va_por_detras_en_un_movimiento_seguido() {
        // A velocidad constante, la media hacia los dos lados cae justo donde esta.
        let recta: Vec<(u64, i32, i32)> = (0..=100u64).map(|k| (k * 8, (k * 8) as i32, 0)).collect();
        let (x, _) = sitio_del_puntero(&recta, 400, true).unwrap();
        assert!((x - 400.0).abs() < 1.0, "va por detras: {x}");
    }

    #[test]
    fn suavizado_quita_el_temblor_de_la_mano() {
        let temblor: Vec<(u64, i32, i32)> =
            (0..100u64).map(|k| (k * 8, 200 + if k % 2 == 0 { 4 } else { -4 }, 0)).collect();
        let (x, _) = sitio_del_puntero(&temblor, 400, true).unwrap();
        assert!((x - 200.0).abs() < 0.6, "el temblor sigue ahi: {x}");
    }

    #[test]
    fn los_movimientos_son_los_cambios_de_sitio() {
        let rastro = [(0, 1, 1), (16, 1, 1), (32, 2, 1), (48, 2, 1), (64, 1, 1)];
        assert_eq!(movimientos(&rastro), vec![0, 32, 64]);
    }

    #[test]
    fn quieto_un_rato_se_va_apagando_y_un_clic_lo_despierta() {
        let movido = [0u64, 1_000];
        assert_eq!(opacidad_del_puntero(&movido, &[], 2_000), 1.0);
        assert!((opacidad_del_puntero(&movido, &[], 2_650) - 0.5).abs() < 1e-6);
        assert_eq!(opacidad_del_puntero(&movido, &[], 2_900), 0.0);
        let clic = [Clic { ms: 2_600, x: 0, y: 0, derecho: false }];
        assert_eq!(opacidad_del_puntero(&movido, &clic, 2_900), 1.0);
    }

    #[test]
    fn apagandose_se_dibuja_a_medias_y_del_todo_apagado_no_se_dibuja() {
        let rastro = [(0u64, 50i32, 50i32)];
        let movs = movimientos(&rastro);
        let fuente = Fuente { rastro: &rastro, movimientos: &movs, ..Fuente::VACIA };
        let ajustes = Ajustes { cursor: 30.0, esconder: true, ..Ajustes::default() };
        let gris = image::Rgba([128, 128, 128, 255]);
        let tocados = |ms: u64| {
            let mut imagen = RgbaImage::from_pixel(120, 120, gris);
            pintar(&mut imagen, ms, &fuente, (120, 120), &[], &ajustes, &mut Caches::default());
            imagen.pixels().filter(|p| **p != gris).count()
        };
        assert!(tocados(500) > 50, "moviendose se ve");
        assert_eq!(tocados(3_000), 0, "quieto tres segundos ya no se ve");
    }

    // S7 (cursor): las cifras de C1, C2, C4 y A4. `src/lib/estudio.test.ts` comprueba las mismas.

    #[test]
    fn mucho_mira_mas_lejos_y_se_ciñe_al_clic() {
        // Un salto de 0 a 100 al segundo, lejos del principio para que ninguna ventana se corte.
        let salto = [(0u64, 0i32, 0i32), (1_000, 100, 0)];
        let (poco, _) = sitio_con(&salto, &[], 1_000, Suavizado::Poco).unwrap();
        let (mucho, _) = sitio_con(&salto, &[], 1_000, Suavizado::Mucho).unwrap();
        assert!((poco - 53.125).abs() < 1e-3, "{poco}");
        assert!((mucho - 51.515_15).abs() < 1e-3, "más cerca del medio: más suave, {mucho}");
        assert_eq!(sitio_con(&salto, &[], 1_000, Suavizado::Nada), Some((100.0, 0.0)));
        // Un clic 40 ms después: la ventana se queda en 40, y en el instante del clic, en nada.
        let clic = [Clic { ms: 1_040, x: 100, y: 0, derecho: false }];
        let (cerca, _) = sitio_con(&salto, &clic, 1_000, Suavizado::Mucho).unwrap();
        assert!((cerca - 58.333_33).abs() < 1e-3, "{cerca}");
        assert_eq!(sitio_con(&salto, &clic, 1_040, Suavizado::Mucho), Some((100.0, 0.0)));
    }

    #[test]
    fn al_escribir_se_va_con_fundido_y_un_clic_lo_trae() {
        let escrito = [TramoEscritura { desde_ms: 1_000, hasta_ms: 3_000, caret: None }];
        let quieto = [0u64];
        let o = |ms, clics: &[Clic]| opacidad_al_escribir(&escrito, &quieto, clics, ms);
        assert_eq!(o(900, &[]), 1.0);
        assert!((o(1_075, &[]) - 0.5).abs() < 1e-6);
        assert_eq!(o(2_000, &[]), 0.0);
        assert!((o(3_100, &[]) - 2.0 / 3.0).abs() < 1e-6, "{}", o(3_100, &[]));
        assert_eq!(o(3_150, &[]), 1.0);
        // Un clic a los 2 s en mitad de lo escrito: entra antes, se queda y se vuelve a ir.
        let clic = [Clic { ms: 2_000, x: 0, y: 0, derecho: false }];
        assert!((o(1_925, &clic) - 0.5).abs() < 1e-6);
        assert_eq!(o(2_000, &clic), 1.0);
        assert_eq!(o(2_800, &clic), 1.0);
        assert!((o(2_875, &clic) - 0.5).abs() < 1e-6);
        assert_eq!(o(2_950, &clic), 0.0);
    }

    #[test]
    fn la_onda_sale_del_aro_y_se_apaga() {
        let (r0, o0, g0) = onda_en(0.0, 1080);
        assert!((r0 - 15.552).abs() < 1e-3 && (o0 - 0.6).abs() < 1e-6 && (g0 - 2.592).abs() < 1e-3, "{r0} {o0} {g0}");
        let (r, o, g) = onda_en(0.5, 1080);
        assert!((r - 60.912).abs() < 1e-2 && (o - 0.15).abs() < 1e-6 && (g - 1.944).abs() < 1e-3, "{r} {o} {g}");
        assert_eq!(onda_en(1.0, 1080).1, 0.0);
    }

    #[test]
    fn la_estela_son_cuatro_copias_cada_vez_mas_claras() {
        assert!(estela_del_puntero(1_000, 0.0).is_empty());
        let copias = estela_del_puntero(1_000, 1.0);
        let instantes: Vec<u64> = copias.iter().map(|c| c.0).collect();
        assert_eq!(instantes, vec![930, 948, 965, 983]);
        assert!((copias[0].1 - 0.11).abs() < 1e-6 && (copias[3].1 - 0.44).abs() < 1e-6);
        // A media fuerza, la mitad de lejos; y al principio del vídeo, solo las que caben.
        assert_eq!(estela_del_puntero(1_000, 0.5).first().map(|c| c.0), Some(965));
        assert_eq!(estela_del_puntero(20, 1.0).len(), 1);
    }
}
