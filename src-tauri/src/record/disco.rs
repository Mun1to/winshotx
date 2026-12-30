//! El sitio que le queda al disco mientras se graba.
//!
//! Los fotogramas se guardan sin perdida, y eso ocupa: una grabacion de 70 minutos de Munir
//! dejo 29 GB en la carpeta temporal. Nadie miraba si cabian. Con el disco lleno fallaba el
//! escritor y se perdia la grabacion entera (30-dic-2026). Ahora se mira cada dos segundos: la
//! barra dice los minutos que quedan y, antes de que falte sitio para guardarla, se para sola.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Lo que no se toca, pase lo que pase: el equipo tambien necesita disco para funcionar.
const COLCHON: u64 = 1_000_000_000;

/// Con menos tiempo que este por delante, la barra lo dice.
const AVISO_MS: u64 = 10 * 60_000;

/// El ritmo se mira en este ultimo rato: un video a pantalla completa ocupa muchisimo mas
/// que los diez minutos quietos de antes, y la media de toda la grabacion no lo ensennaria.
const VENTANA_MS: u64 = 30_000;

/// Antes de esto no hay ritmo que medir: el primer fotograma va entero y dispara la cuenta.
const RITMO_DESDE_MS: u64 = 3_000;

const CADA: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disco {
    Holgado,
    /// Lo que se puede seguir grabando, en milisegundos.
    Queda(u64),
    /// Hay que parar ya, mientras aun cabe el archivo que sale de guardarla.
    Lleno,
}

impl Disco {
    pub fn queda_ms(self) -> Option<u64> {
        match self {
            Disco::Queda(ms) => Some(ms),
            _ => None,
        }
    }
}

/// Mira el disco de una grabacion, y dice cuanto queda.
pub struct Vigia {
    carpeta: PathBuf,
    colchon: u64,
    /// Lo que pesa por milisegundo el MP4 de esta grabacion.
    mp4_por_ms: f64,
    /// `(ms grabados, bytes escritos)`, para el ritmo del ultimo rato.
    muestras: VecDeque<(u64, u64)>,
    mirado: Option<Instant>,
    ultimo: Disco,
}

impl Vigia {
    pub fn nuevo(carpeta: &Path, bits_por_segundo: u32) -> Self {
        Self::con_libre(carpeta, bits_por_segundo, libre(carpeta))
    }

    fn con_libre(carpeta: &Path, bits_por_segundo: u32, libre: Option<u64>) -> Self {
        Self {
            carpeta: carpeta.to_path_buf(),
            // En un disco que ya empieza justo se puede seguir grabando algo corto.
            colchon: libre.map_or(COLCHON, |l| COLCHON.min(l / 2)),
            mp4_por_ms: f64::from(bits_por_segundo) / 8_000.0,
            muestras: VecDeque::new(),
            mirado: None,
            ultimo: Disco::Holgado,
        }
    }

    /// Se puede llamar en cada vuelta de la barra: solo pregunta de verdad cada dos segundos.
    pub fn mirar(&mut self, grabado_ms: u64, escrito: u64) -> Disco {
        if self.mirado.is_some_and(|m| m.elapsed() < CADA) {
            return self.ultimo;
        }
        self.mirado = Some(Instant::now());
        // Si el sistema no lo dice, no se para una grabacion por no saberlo.
        if let Some(libre) = libre(&self.carpeta) {
            self.ultimo = self.decidir(libre, grabado_ms, escrito);
        }
        self.ultimo
    }

    fn decidir(&mut self, libre: u64, grabado_ms: u64, escrito: u64) -> Disco {
        // Guardarla escribe un MP4 con los fotogramas todavia en el disco: su sitio crece con
        // cada minuto grabado, y si no se aparta, la grabacion se salva y no se puede sacar.
        let reserva = self.colchon + (self.mp4_por_ms * grabado_ms as f64) as u64;
        if libre <= reserva {
            return Disco::Lleno;
        }
        // La vista previa es otro MP4 igual, que se escribe a la vez; y el de guardar, el que
        // se va apartando.
        let ritmo = self.ritmo(grabado_ms, escrito) + 2.0 * self.mp4_por_ms;
        let queda = ((libre - reserva) as f64 / ritmo.max(1.0)) as u64;
        if queda < AVISO_MS {
            Disco::Queda(queda)
        } else {
            Disco::Holgado
        }
    }

    /// Bytes por milisegundo: lo que manda es lo que vaya mas deprisa, el ultimo rato o la
    /// media, para que una pausa quieta no prometa minutos que no hay.
    fn ritmo(&mut self, grabado_ms: u64, escrito: u64) -> f64 {
        self.muestras.push_back((grabado_ms, escrito));
        while self.muestras.len() > 2 && grabado_ms.saturating_sub(self.muestras[1].0) >= VENTANA_MS {
            self.muestras.pop_front();
        }
        if grabado_ms < RITMO_DESDE_MS {
            return 0.0;
        }
        let media = escrito as f64 / grabado_ms as f64;
        let (ms, bytes) = self.muestras[0];
        let rato = grabado_ms - ms;
        if rato < RITMO_DESDE_MS {
            return media;
        }
        media.max((escrito - bytes) as f64 / rato as f64)
    }
}

/// Los bytes que puede escribir ESTE usuario en el disco de esa carpeta.
#[cfg(windows)]
pub fn libre(carpeta: &Path) -> Option<u64> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut para_mi = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(carpeta), Some(&mut para_mi), None, None) }.ok()?;
    Some(para_mi)
}

#[cfg(target_os = "linux")]
pub fn libre(carpeta: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let ruta = std::ffi::CString::new(carpeta.as_os_str().as_bytes()).ok()?;
    let mut datos = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::statvfs(ruta.as_ptr(), datos.as_mut_ptr()) } != 0 {
        return None;
    }
    let datos = unsafe { datos.assume_init() };
    Some(datos.f_bavail as u64 * datos.f_frsize as u64)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn libre(_carpeta: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;
    /// 1920x1200 a 30 por segundo y calidad 75, como la vista previa.
    const BPS: u32 = 11_059_200;
    /// Los 29 GB en 70 minutos de Munir.
    const REAL_POR_MS: u64 = 29 * GB / (70 * 60_000);

    fn vigia(libre: u64) -> Vigia {
        Vigia::con_libre(Path::new("."), BPS, Some(libre))
    }

    /// La grabacion que lo empezo todo, en un disco donde no cabe entera: avisa con tiempo,
    /// se para antes del final y lo que deja libre llega para guardar su MP4.
    #[test]
    fn la_de_setenta_minutos_avisa_y_se_para_con_sitio_para_guardarla() {
        let al_empezar = 20 * GB;
        let mut vigia = vigia(al_empezar);
        let (mut aviso, mut parada) = (None, None);
        let mut antes = u64::MAX;
        for ms in (0..70 * 60_000u64).step_by(2_000) {
            let escrito = ms * REAL_POR_MS;
            let previa = (f64::from(BPS) / 8_000.0 * ms as f64) as u64;
            let libre = al_empezar.saturating_sub(escrito + previa);
            match vigia.decidir(libre, ms, escrito) {
                Disco::Holgado => assert!(aviso.is_none(), "a los {ms} ms deja de avisar"),
                Disco::Queda(queda) => {
                    aviso.get_or_insert(ms);
                    assert!(queda <= antes, "los minutos que quedan no pueden subir a ritmo fijo");
                    antes = queda;
                }
                Disco::Lleno => {
                    parada = Some((ms, libre));
                    break;
                }
            }
        }
        let aviso = aviso.expect("no ha avisado");
        let (parada, libre) = parada.expect("no se ha parado, y no cabia");
        let margen = parada - aviso;
        assert!(margen.abs_diff(AVISO_MS) < 10_000, "aviso {margen} ms antes de parar");
        let mp4 = u64::from(BPS) / 8 * parada / 1000;
        assert!(libre >= mp4 + GB * 9 / 10, "quedan {libre} bytes y su MP4 ocupa {mp4}");
    }

    #[test]
    fn con_sitio_de_sobra_no_dice_nada() {
        let mut vigia = vigia(500 * GB);
        for ms in (0..60 * 60_000u64).step_by(2_000) {
            assert_eq!(vigia.decidir(500 * GB - ms * REAL_POR_MS, ms, ms * REAL_POR_MS), Disco::Holgado);
        }
    }

    /// Diez minutos quietos y luego un video a pantalla completa: manda el ultimo rato.
    #[test]
    fn si_de_golpe_ocupa_mas_los_minutos_se_acortan() {
        let mut vigia = vigia(40 * GB);
        let quieto = 10 * 60_000u64;
        for ms in (0..quieto).step_by(2_000) {
            assert_eq!(vigia.decidir(40 * GB, ms, ms * 100), Disco::Holgado);
        }
        // 60 MB por segundo.
        let escrito = |ms: u64| quieto * 100 + (ms - quieto) * 60_000;
        let mut queda = None;
        for ms in (quieto..quieto + 40_000).step_by(2_000) {
            queda = vigia.decidir(40 * GB - escrito(ms), ms, escrito(ms)).queda_ms();
        }
        let queda = queda.expect("a este ritmo quedan menos de diez minutos");
        assert!((8 * 60_000..10 * 60_000).contains(&queda), "dice {queda} ms");
    }

    /// Quien empieza con poco disco puede grabar algo corto: antes podia, y se le deja.
    #[test]
    fn con_un_disco_ya_justo_se_puede_empezar() {
        let mut vigia = vigia(GB / 2);
        assert!(matches!(vigia.decidir(GB / 2, 0, 0), Disco::Queda(_)));
        assert_eq!(vigia.decidir(GB / 5, 60_000, GB / 4), Disco::Lleno);
    }

    /// Con la grabacion en pausa tambien se puede llenar el disco: lo llena otro programa.
    #[test]
    fn en_pausa_tambien_mira() {
        let mut vigia = vigia(50 * GB);
        for _ in 0..40 {
            assert_eq!(vigia.decidir(50 * GB, 60_000, GB / 2), Disco::Holgado);
        }
        assert_eq!(vigia.decidir(GB / 2, 60_000, GB / 2), Disco::Lleno);
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn el_disco_de_verdad_contesta() {
        assert!(libre(&std::env::temp_dir()).is_some_and(|b| b > 0));
        assert_eq!(libre(Path::new("Z:/no/existe/winshotx")), None);
    }
}
