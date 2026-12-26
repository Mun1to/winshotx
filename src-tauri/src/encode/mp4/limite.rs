//! El límite es del archivo entero, incluido el sonido y el contenedor. La tasa que acepta
//! el codificador es una media, así que la última palabra la tiene el tamaño en disco.
use super::{Perfil, LADO_MINIMO};
use crate::error::Result;
use std::path::Path;

const NO_CABE: &str =
    "El vídeo no cabe en el límite. Recorta el vídeo o aumenta el límite de tamaño.";
const INTENTOS: usize = 3;
const MIN_VIDEO: u32 = 64_000;

fn ajustar(mut perfil: Perfil, video_bps: u32, escala_maxima: f64) -> Perfil {
    // Con pocos bits por píxel se ve mejor una imagen más pequeña que una llena de bloques.
    // Se escala la composición terminada, sin mover el recorte, las marcas ni la cámara.
    let pixeles = f64::from(perfil.width) * f64::from(perfil.height) * f64::from(perfil.fps.max(1));
    let escala = (f64::from(video_bps) / (0.05 * pixeles))
        .sqrt()
        .min(escala_maxima)
        .max(f64::from(LADO_MINIMO) / f64::from(perfil.width.min(perfil.height).max(1)))
        .min(1.0);
    let par = |lado| ((f64::from(lado) * escala / 2.0) as u32).max(1) * 2;
    perfil.width = par(perfil.width);
    perfil.height = par(perfil.height);
    perfil.video_bps = video_bps;
    perfil
}

pub(crate) fn guardar_con_limite(
    destino: &Path,
    mb: u16,
    duracion_ms: u64,
    con_audio: bool,
    mut perfil: Perfil,
    mut codificar: impl FnMut(&Path, &Perfil, bool) -> Result<()>,
) -> Result<()> {
    // MB decimales. Dejamos un 4 % para el índice, el contenedor y las variaciones del H.264.
    let limite = u64::from(mb) * 1_000_000;
    let presupuesto = limite * 8 * 960 / duracion_ms.max(1);
    perfil.audio_bps = match (con_audio, presupuesto) {
        (false, _) => 0,
        (true, 0..=799_999) => 96_000,
        (true, 800_000..=1_999_999) => 128_000,
        _ => 192_000,
    };
    let audio = u64::from(perfil.audio_bps);
    if presupuesto <= audio {
        return Err(NO_CABE.into());
    }
    let video = (presupuesto - audio).min(u64::from(perfil.video_bps)) as u32;
    perfil = ajustar(perfil, video.max(MIN_VIDEO), 1.0);

    // También «Guardar en…» puede apuntar a un archivo existente. No se toca hasta tener
    // un MP4 cerrado y verificado. El temporal vecino permite renombrar en el mismo volumen.
    let dir = tempfile::tempdir_in(destino.parent().unwrap_or(Path::new(".")))?;
    for intento in 0..INTENTOS {
        let ruta = dir.path().join("video.mp4");
        codificar(&ruta, &perfil, intento > 0)?;
        let bytes = ruta.metadata()?.len();
        if bytes > 0 && bytes < limite {
            std::fs::rename(ruta, destino)?;
            return Ok(());
        }
        if bytes == 0 || intento + 1 == INTENTOS {
            break;
        }
        std::fs::remove_file(ruta)?;
        // El AAC no se reduce al bajar el H.264. Se descuenta antes de corregir la tasa.
        let bytes_audio = audio * duracion_ms / 8_000;
        let factor = 0.90 * (limite - bytes_audio) as f64 / (bytes - bytes_audio) as f64;
        let video = (f64::from(perfil.video_bps) * factor) as u32;
        perfil = ajustar(perfil, video.max(MIN_VIDEO), factor.sqrt().min(0.85));
    }
    Err(NO_CABE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn perfil() -> Perfil {
        Perfil {
            width: 1920,
            height: 1080,
            fps: 30,
            video_bps: 10_000_000,
            audio_bps: 192_000,
        }
    }

    #[test]
    fn un_clip_corto_no_se_agranda_y_el_sonido_solo_se_reserva_si_sale() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("clip.mp4");
        for (ms, audio, esperada) in [
            (5_000, true, 10_000_000),
            (60_000, true, 2_368_000),
            (60_000, false, 2_560_000),
        ] {
            guardar_con_limite(&ruta, 20, ms, audio, perfil(), |p, perfil, repite| {
                assert!(!repite);
                assert_eq!(perfil.video_bps, esperada);
                if ms == 5_000 {
                    assert_eq!((perfil.width, perfil.height), (1920, 1080));
                } else {
                    assert!(perfil.width < 1920 && perfil.height < 1080);
                    assert_eq!((perfil.width % 2, perfil.height % 2), (0, 0));
                    assert!((perfil.width as f64 / perfil.height as f64 - 16.0 / 9.0).abs() < 0.01);
                }
                fs::write(p, b"mp4")?;
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn si_se_pasa_reintenta_sin_publicar_hasta_estar_por_debajo_del_limite_decimal() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("elegido.mp4");
        fs::write(&ruta, b"anterior").unwrap();
        let mut tasas = Vec::new();
        guardar_con_limite(&ruta, 20, 90_000, true, perfil(), |p, perfil, repite| {
            assert_eq!(fs::read(&ruta).unwrap(), b"anterior");
            assert_eq!(repite, !tasas.is_empty());
            tasas.push(perfil.video_bps);
            fs::File::create(p)?.set_len([23_000_000, 20_000_000, 19_999_999][tasas.len() - 1])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(tasas.len(), 3);
        assert!(tasas.windows(2).all(|par| par[1] < par[0]));
        assert_eq!(ruta.metadata().unwrap().len(), 19_999_999);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn un_fallo_o_un_limite_imposible_no_pisan_el_original_ni_dejan_temporales() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("original.mp4");
        fs::write(&ruta, b"anterior").unwrap();
        for (ms, fallo, intentos) in [(60_000, false, 3), (60_000, true, 1), (2_000_000, false, 0)]
        {
            let mut n = 0;
            let resultado = guardar_con_limite(&ruta, 20, ms, true, perfil(), |p, _, _| {
                n += 1;
                fs::File::create(p)?.set_len(21_000_000)?;
                if fallo {
                    return Err("fallo del codificador".into());
                }
                Ok(())
            });
            assert!(resultado.is_err());
            assert_eq!(n, intentos);
            assert_eq!(fs::read(&ruta).unwrap(), b"anterior");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }
}
