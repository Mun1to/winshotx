//! Issue #28: el anillo de los ultimos segundos en video (H.264, con el codificador de la
//! tarjeta grafica) frente al de ahora (QOI, sin perdida, solo lo que cambia).
//!
//! Plano antes que codigo: esto mide los dos con el MISMO contenido y el mismo ritmo, sin
//! tocar la pantalla de nadie. El contenido sale del video de la web
//! (`frontlaxweb/video/winshotx-0.5.mp4`, 1920x1080 a 30): sus fotogramas son «algo
//! moviendose», y uno de ellos quieto con un cuadrado de 24 px cruzandolo es «el escritorio
//! con el raton moviendose». La pantalla quieta del todo no se mide: no manda fotogramas y
//! ninguno de los dos escribe nada.
//!
//! Se alimenta a tiempo real (un fotograma cada 1000/fps ms), que es lo que hace el anillo:
//! asi el codificador tiene su ritmo y su cola de verdad, y la CPU que sale es la del
//! proceso entero (todos sus hilos, tambien los de Media Foundation) partida por los
//! segundos de contenido. Siempre en release:
//!
//!     cargo test --release --lib medir_el_anillo_en_video -- --ignored --nocapture --test-threads=1
#[cfg(all(test, windows))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use windows_capture::encoder::{
        AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder, VideoSettingsSubType,
    };

    use crate::record::buffer::{Anillo, ImagenDelAnillo};
    use crate::record::FrameCache;

    fn cpu_del_proceso() -> Duration {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

        let mut creacion = FILETIME::default();
        let mut salida = FILETIME::default();
        let mut nucleo = FILETIME::default();
        let mut usuario = FILETIME::default();
        unsafe {
            GetProcessTimes(GetCurrentProcess(), &mut creacion, &mut salida, &mut nucleo, &mut usuario)
                .expect("no se ha podido leer el tiempo de CPU");
        }
        let cien_ns = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Duration::from_nanos((cien_ns(nucleo) + cien_ns(usuario)) * 100)
    }

    fn video_de_la_web() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontlaxweb/video/winshotx-0.5.mp4")
    }

    /// `cuantos` fotogramas del video de la web, saltandose `saltar`, a la medida pedida.
    fn fotogramas_del_video(ancho: u32, alto: u32, saltar: usize, cuantos: usize) -> Vec<Vec<u8>> {
        let mut lector = crate::encode::fondo_video::abrir(&video_de_la_web()).expect("abrir el video de la web");
        let mut fuera = Vec::new();
        let mut leidos = 0usize;
        while fuera.len() < cuantos {
            let Some(cuadro) = lector.siguiente().expect("leer el video") else { break };
            leidos += 1;
            if leidos <= saltar {
                continue;
            }
            let imagen = crate::encode::escalar::a_medida(&cuadro.imagen, ancho, alto);
            fuera.push(imagen.into_raw());
        }
        assert!(!fuera.is_empty(), "el video de la web no ha dado fotogramas");
        fuera
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Contenido {
        /// Un fotograma quieto del video (la interfaz de winshotx) con un cuadrado blanco de
        /// 24 px que lo cruza: el escritorio de trabajo con el raton moviendose.
        Escritorio,
        /// Los fotogramas del video seguidos: lo que cambia en el video de la web.
        Video,
        /// Un fotograma del video que se desplaza 7 px a cada fotograma: la pantalla entera
        /// cambia siempre, como al bajar por una web o en un juego. Es el techo de QOI.
        Paneo,
    }

    struct Fuente {
        ancho: u32,
        alto: u32,
        contenido: Contenido,
        fotos: Vec<Vec<u8>>,
    }

    impl Fuente {
        fn nueva(ancho: u32, alto: u32, contenido: Contenido) -> Self {
            // A 4K cada fotograma son 33 MB: se cargan menos y se repiten.
            let cuantos = match contenido {
                Contenido::Escritorio | Contenido::Paneo => 1,
                Contenido::Video if ancho > 2000 => 16,
                Contenido::Video => 48,
            };
            Self { ancho, alto, contenido, fotos: fotogramas_del_video(ancho, alto, 240, cuantos) }
        }

        /// El fotograma `i`, en RGBA.
        fn foto(&self, i: usize) -> Vec<u8> {
            match self.contenido {
                Contenido::Video => self.fotos[i % self.fotos.len()].clone(),
                Contenido::Paneo => {
                    let base = &self.fotos[0];
                    let fila = self.ancho as usize * 4;
                    let corre = (i * 7 * 4) % fila;
                    let mut foto = vec![0u8; base.len()];
                    for (d, s) in foto.chunks_exact_mut(fila).zip(base.chunks_exact(fila)) {
                        d[..fila - corre].copy_from_slice(&s[corre..]);
                        d[fila - corre..].copy_from_slice(&s[..corre]);
                    }
                    foto
                }
                Contenido::Escritorio => {
                    let mut foto = self.fotos[0].clone();
                    let lado = 24u32;
                    let paso = 9u32;
                    let x = (i as u32 * paso) % (self.ancho - lado);
                    let y = (self.alto / 3 + (i as u32 * 5) % (self.alto / 3)).min(self.alto - lado);
                    for dy in 0..lado {
                        let fila = ((y + dy) * self.ancho + x) as usize * 4;
                        for p in foto[fila..fila + lado as usize * 4].chunks_exact_mut(4) {
                            p.copy_from_slice(&[255, 255, 255, 255]);
                        }
                    }
                    foto
                }
            }
        }
    }

    /// RGBA de arriba abajo a BGRA de abajo arriba, que es lo que pide Media Foundation.
    fn a_bgra_de_abajo_arriba(rgba: &[u8], ancho: u32, alto: u32, out: &mut Vec<u8>) {
        let fila = ancho as usize * 4;
        out.resize(rgba.len(), 0);
        for (y, destino) in out.chunks_exact_mut(fila).enumerate() {
            let origen = &rgba[(alto as usize - 1 - y) * fila..(alto as usize - y) * fila];
            for (d, s) in destino.chunks_exact_mut(4).zip(origen.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            }
        }
    }

    /// Lo que gasta una forma de guardar: CPU del proceso, segundos de pared y bytes.
    #[derive(Debug, Default, Clone)]
    struct Gasto {
        cpu: Duration,
        pared: Duration,
        bytes: u64,
        fotogramas: usize,
        /// Solo el video: lo que tarda en abrirse cada trozo y en cerrarse, de media.
        abrir_trozo: Duration,
        cerrar_trozo: Duration,
        trozos: Vec<(PathBuf, Vec<u64>)>,
    }

    const SEGUNDOS: u64 = 10;
    const TROZO_MS: u64 = 5_000;

    /// Alimenta `f` a tiempo real con los fotogramas de la fuente.
    fn a_tiempo_real(fuente: &Fuente, fps: u32, mut f: impl FnMut(Vec<u8>, u64)) -> (Duration, Duration, usize) {
        let total = (SEGUNDOS * u64::from(fps)) as usize;
        let cpu0 = cpu_del_proceso();
        let t0 = Instant::now();
        for i in 0..total {
            let ts = i as u64 * 1000 / u64::from(fps);
            // Fabricar el fotograma no es del anillo: se hace antes de esperar su turno,
            // pero su CPU cuenta y se resta con la `base`.
            let foto = fuente.foto(i);
            let toca = Duration::from_millis(ts);
            if let Some(falta) = toca.checked_sub(t0.elapsed()) {
                std::thread::sleep(falta);
            }
            f(foto, ts);
        }
        (cpu_del_proceso() - cpu0, t0.elapsed(), total)
    }

    /// Solo lo comun a los dos: fabricar el fotograma y compararlo con el anterior.
    fn base(fuente: &Fuente, fps: u32) -> Gasto {
        let mut imagen = ImagenDelAnillo::nueva(fuente.ancho, fuente.alto, None);
        let (cpu, pared, fotogramas) = a_tiempo_real(fuente, fps, |foto, _| {
            drop(imagen.recibir_rgba(foto));
        });
        Gasto { cpu, pared, fotogramas, ..Default::default() }
    }

    /// El anillo de ahora: QOI de lo que cambia, en trozos de cinco segundos.
    fn qoi(fuente: &Fuente, fps: u32, dir: &Path) -> Gasto {
        let _ = std::fs::remove_dir_all(dir);
        let mut anillo = Anillo::nuevo(dir, 120_000, fps, u64::MAX).unwrap();
        let mut imagen = ImagenDelAnillo::nueva(fuente.ancho, fuente.alto, None);
        let (cpu, pared, fotogramas) = a_tiempo_real(fuente, fps, |foto, ts| {
            drop(imagen.recibir_rgba(foto));
            imagen.guardar(&mut anillo, ts).unwrap();
        });
        let bytes = anillo.escritos();
        anillo.limpiar();
        Gasto { cpu, pared, bytes, fotogramas, ..Default::default() }
    }

    fn nuevo_codificador(ruta: &Path, ancho: u32, alto: u32, fps: u32, bitrate: u32) -> VideoEncoder {
        VideoEncoder::new(
            VideoSettingsBuilder::new(ancho, alto)
                .sub_type(VideoSettingsSubType::H264)
                .frame_rate(fps)
                .bitrate(bitrate),
            AudioSettingsBuilder::default().disabled(true),
            ContainerSettingsBuilder::default(),
            ruta,
        )
        .expect("abrir el codificador")
    }

    /// El prototipo: cada trozo de cinco segundos es un MP4 que empieza en fotograma clave.
    /// Solo se manda lo que cambio (como ahora, la pantalla quieta no manda nada).
    fn h264(fuente: &Fuente, fps: u32, bitrate: u32, dir: &Path) -> Gasto {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let mut imagen = ImagenDelAnillo::nueva(fuente.ancho, fuente.alto, None);
        let mut bgra = Vec::new();
        let mut actual: Option<(VideoEncoder, PathBuf, Vec<u64>, u64)> = None;
        let mut gasto = Gasto::default();
        let mut abrir = Duration::ZERO;
        let mut cerrar = Duration::ZERO;
        let mut numero = 0;
        let (ancho, alto) = (fuente.ancho, fuente.alto);
        let (cpu, pared, fotogramas) = a_tiempo_real(fuente, fps, |foto, ts| {
            // Con los dos contenidos cambia algo en cada fotograma: se manda siempre. En la app
            // lo dice `recibir` (sus pistas vacias son «nada»).
            drop(imagen.recibir_rgba(foto));
            if actual.as_ref().is_some_and(|(_, _, _, desde)| ts - desde >= TROZO_MS) {
                let (codificador, ruta, tiempos, _) = actual.take().unwrap();
                let t = Instant::now();
                codificador.finish().unwrap();
                cerrar += t.elapsed();
                gasto.trozos.push((ruta, tiempos));
            }
            if actual.is_none() {
                let ruta = dir.join(format!("trozo-{numero}.mp4"));
                numero += 1;
                let t = Instant::now();
                let codificador = nuevo_codificador(&ruta, ancho, alto, fps, bitrate);
                abrir += t.elapsed();
                actual = Some((codificador, ruta, Vec::new(), ts));
            }
            let (codificador, _, tiempos, _) = actual.as_mut().unwrap();
            a_bgra_de_abajo_arriba(actual_de(&imagen), ancho, alto, &mut bgra);
            codificador.send_frame_buffer(&bgra, ts as i64 * 10_000).unwrap();
            tiempos.push(ts);
        });
        let cpu0 = cpu_del_proceso();
        if let Some((codificador, ruta, tiempos, _)) = actual.take() {
            let t = Instant::now();
            codificador.finish().unwrap();
            cerrar += t.elapsed();
            gasto.trozos.push((ruta, tiempos));
        }
        gasto.cpu = cpu + (cpu_del_proceso() - cpu0);
        gasto.pared = pared;
        gasto.fotogramas = fotogramas;
        gasto.bytes = gasto.trozos.iter().map(|(r, _)| std::fs::metadata(r).map(|m| m.len()).unwrap_or(0)).sum();
        let n = gasto.trozos.len().max(1) as u32;
        gasto.abrir_trozo = abrir / n;
        gasto.cerrar_trozo = cerrar / n;
        gasto
    }

    fn actual_de(imagen: &ImagenDelAnillo) -> &Vec<u8> {
        imagen.actual_para_bancos()
    }

    /// PSNR (dB) de lo decodificado frente a lo que se mando, en el primer trozo. Y cuantos
    /// fotogramas salen frente a cuantos entraron, que es lo que deja coser por orden.
    fn calidad(fuente: &Fuente, fps: u32, trozo: &Path, tiempos: &[u64]) -> (f64, usize, Vec<u64>) {
        calidad_con(fuente, fps, trozo, tiempos, None)
    }

    /// Lo mismo, con la fuente repetida cada `ciclo` fotogramas (la via de textura). Se
    /// compara con el que toca y con sus dos vecinos y vale el mejor: el reloj del MP4
    /// redondea y a 60 por segundo un fotograma de diferencia hundia el numero sin motivo.
    fn calidad_con(fuente: &Fuente, fps: u32, trozo: &Path, tiempos: &[u64], ciclo: Option<usize>) -> (f64, usize, Vec<u64>) {
        let mut lector = crate::encode::fondo_video::abrir(trozo).expect("abrir el trozo");
        let mut suma = 0f64;
        let mut n = 0usize;
        let mut salen = Vec::new();
        while let Some(cuadro) = lector.siguiente().expect("leer el trozo") {
            salen.push(cuadro.desde_ms);
            // El fotograma que se mando en ese instante (el primero del trozo es el 0).
            let ts = tiempos[0] + cuadro.desde_ms;
            let i = ((ts * u64::from(fps) + 500) / 1000) as usize;
            if n < 30 {
                let mejor = [i.saturating_sub(1), i, i + 1]
                    .into_iter()
                    .map(|j| {
                        let original = fuente.foto(ciclo.map_or(j, |c| j % c));
                        let mut mse = 0f64;
                        let mut cuenta = 0f64;
                        for (a, b) in cuadro.imagen.as_raw().chunks_exact(4).zip(original.chunks_exact(4)).step_by(7) {
                            for c in 0..3 {
                                let d = f64::from(a[c]) - f64::from(b[c]);
                                mse += d * d;
                                cuenta += 1.0;
                            }
                        }
                        let mse = (mse / cuenta).max(1e-9);
                        10.0 * (255.0f64 * 255.0 / mse).log10()
                    })
                    .fold(0f64, f64::max);
                suma += mejor;
            }
            n += 1;
        }
        (suma / n.min(30).max(1) as f64, n, salen)
    }

    /// Lo que tarda rescatar: leer los trozos de video y dejarlos en el formato de siempre
    /// (QOI de lo que cambia, un `frames.bin` por trozo), uno detras de otro y a la vez.
    fn rescatar(trozos: &[(PathBuf, Vec<u64>)], dir: &Path) -> (Duration, Duration, u64) {
        let un_trozo = |(ruta, tiempos): &(PathBuf, Vec<u64>), destino: PathBuf| -> u64 {
            let mut lector = crate::encode::fondo_video::abrir(ruta).unwrap();
            let mut cache = FrameCache::en_archivo(&destino).unwrap();
            while let Some(cuadro) = lector.siguiente().unwrap() {
                let (w, h) = cuadro.imagen.dimensions();
                cache.push_rgba(cuadro.imagen.as_raw(), w, h, tiempos[0] + cuadro.desde_ms).unwrap();
            }
            let bytes = cache.bytes_written();
            cache.finish(TROZO_MS, 30).unwrap();
            bytes
        };
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let t = Instant::now();
        let mut bytes = 0;
        for (i, trozo) in trozos.iter().enumerate() {
            bytes += un_trozo(trozo, dir.join(format!("seguido-{i}.bin")));
        }
        let seguido = t.elapsed();
        let t = Instant::now();
        std::thread::scope(|s| {
            for (i, trozo) in trozos.iter().enumerate() {
                let destino = dir.join(format!("a-la-vez-{i}.bin"));
                s.spawn(move || un_trozo(trozo, destino));
            }
        });
        let a_la_vez = t.elapsed();
        let _ = std::fs::remove_dir_all(dir);
        (seguido, a_la_vez, bytes)
    }

    fn mb_s(bytes: u64) -> f64 {
        bytes as f64 / 1_048_576.0 / SEGUNDOS as f64
    }

    fn nucleos(gasto: &Gasto, base: &Gasto) -> f64 {
        let cpu = gasto.cpu.saturating_sub(base.cpu);
        cpu.as_secs_f64() / SEGUNDOS as f64 * 100.0
    }

    /// El bitrate que se propone: 0,1 bits por pixel y fotograma, entre 2 y 60 Mbps.
    /// (1080p a 60: 12,4 Mbps; a 15: 3,1 Mbps.)
    fn bitrate_propuesto(ancho: u32, alto: u32, fps: u32, bpp: f64) -> u32 {
        (f64::from(ancho) * f64::from(alto) * f64::from(fps) * bpp).clamp(2_000_000.0, 60_000_000.0) as u32
    }

    #[test]
    #[ignore = "es un banco de medida: usa el codificador de la tarjeta grafica unos minutos"]
    fn medir_el_anillo_en_video() {
        let raiz = std::env::temp_dir().join("winshotx-anillo-video");
        let medidas: &[(u32, u32)] = &[(1920, 1080), (3840, 2160)];
        let mut informe = String::new();
        informe.push_str(
            "| medida | fps | contenido | QOI MB/s | QOI % nucleo | H.264 Mbps | H.264 MB/s | H.264 % nucleo | veces menos | PSNR dB | fotogramas entran/salen | abrir/cerrar trozo ms | rescatar 10 s seguido/a la vez ms |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        );
        let bpp: f64 = std::env::var("WINSHOTX_BPP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.1);
        for &(ancho, alto) in medidas {
            for contenido in [Contenido::Escritorio, Contenido::Video] {
                let fuente = Fuente::nueva(ancho, alto, contenido);
                for fps in [15u32, 60] {
                    let base = base(&fuente, fps);
                    let qoi = qoi(&fuente, fps, &raiz.join("qoi"));
                    let bitrate = bitrate_propuesto(ancho, alto, fps, bpp);
                    let video = h264(&fuente, fps, bitrate, &raiz.join("h264"));
                    let (psnr, salen, _) = video
                        .trozos
                        .first()
                        .map(|(ruta, tiempos)| calidad(&fuente, fps, ruta, tiempos))
                        .unwrap_or((0.0, 0, Vec::new()));
                    let entran = video.trozos.first().map(|(_, t)| t.len()).unwrap_or(0);
                    let (seguido, a_la_vez, _) = rescatar(&video.trozos, &raiz.join("rescate"));
                    let linea = format!(
                        "| {ancho}x{alto} | {fps} | {contenido:?} | {:.1} | {:.0} | {:.1} | {:.2} | {:.2} | {:.0}x | {psnr:.1} | {entran}/{salen} | {:.0}/{:.0} | {:.0}/{:.0} |\n",
                        mb_s(qoi.bytes),
                        nucleos(&qoi, &base),
                        f64::from(bitrate) / 1e6,
                        mb_s(video.bytes),
                        nucleos(&video, &base),
                        qoi.bytes as f64 / video.bytes.max(1) as f64,
                        video.abrir_trozo.as_secs_f64() * 1000.0,
                        video.cerrar_trozo.as_secs_f64() * 1000.0,
                        seguido.as_secs_f64() * 1000.0,
                        a_la_vez.as_secs_f64() * 1000.0,
                    );
                    eprint!("{linea}");
                    informe.push_str(&linea);
                    let _ = std::fs::remove_dir_all(raiz.join("h264"));
                }
            }
        }
        let _ = std::fs::create_dir_all(&raiz);
        std::fs::write(raiz.join(format!("informe-bpp-{bpp}.md")), &informe).unwrap();
        eprintln!("\n{informe}");
    }

    // --- Prototipo 2: el escritor de Media Foundation, con el control de calidad a mano ---

    use windows::core::{Interface, HSTRING};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET,
        D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Media::MediaFoundation::*;

    fn empaquetar(alto: u32, bajo: u32) -> u64 {
        (u64::from(alto) << 32) | u64::from(bajo)
    }

    fn atributos(cuantos: u32) -> IMFAttributes {
        let mut atributos = None;
        unsafe { MFCreateAttributes(&mut atributos, cuantos) }.unwrap();
        atributos.unwrap()
    }

    /// Como se reparte el bitrate.
    #[derive(Clone, Copy, Debug)]
    enum Control {
        /// Calidad constante (0-100): lo quieto no gasta, lo que se mueve gasta lo que pida.
        Calidad(u32),
        /// VBR con media y pico: lo quieto gasta menos que la media.
        Vbr { media: u32, pico: u32 },
    }

    /// Por donde le llegan los fotogramas al codificador.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Via {
        /// Bufer de memoria en BGRA: Windows convierte a NV12 por CPU.
        Memoria,
        /// Bufer de memoria, pero con la tarjeta gráfica dada al escritor (convierte ella).
        MemoriaConTarjeta,
        /// Textura de la tarjeta gráfica (en la app seria la de la captura, sin bajar a la CPU).
        Textura,
    }

    struct Tarjeta {
        dispositivo: ID3D11Device,
        contexto: ID3D11DeviceContext,
        gestor: IMFDXGIDeviceManager,
    }

    fn tarjeta() -> Tarjeta {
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
            )
            .unwrap();
        }
        let dispositivo: ID3D11Device = dispositivo.unwrap();
        let contexto = contexto.unwrap();
        let multi: windows::Win32::Graphics::Direct3D11::ID3D11Multithread = dispositivo.cast().unwrap();
        unsafe {
            let _ = multi.SetMultithreadProtected(true);
        }
        let mut token = 0u32;
        let mut gestor = None;
        unsafe {
            MFCreateDXGIDeviceManager(&mut token, &mut gestor).unwrap();
        }
        let gestor = gestor.unwrap();
        unsafe { gestor.ResetDevice(&dispositivo, token).unwrap() };
        Tarjeta { dispositivo, contexto, gestor }
    }

    /// Cuantas texturas distintas se precargan para la via de textura: la fuente se repite
    /// cada `CICLO` fotogramas (y la calidad se compara con lo mismo).
    const CICLO: usize = 48;

    struct Escritor {
        escritor: IMFSinkWriter,
        flujo: u32,
        dura: i64,
        via: Via,
        texturas: Vec<ID3D11Texture2D>,
        siguiente: usize,
    }

    impl Escritor {
        fn nuevo(
            ruta: &Path,
            ancho: u32,
            alto: u32,
            fps: u32,
            control: Control,
            via: Via,
            tarjeta: Option<&Tarjeta>,
            texturas: Vec<ID3D11Texture2D>,
        ) -> Self {
            let ajustes = atributos(4);
            unsafe {
                ajustes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).unwrap();
                ajustes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4).unwrap();
                if via != Via::Memoria {
                    ajustes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &tarjeta.unwrap().gestor).unwrap();
                }
            }
            let escritor = unsafe { MFCreateSinkWriterFromURL(&HSTRING::from(ruta.as_os_str()), None, &ajustes) }.unwrap();
            let salida = unsafe { MFCreateMediaType() }.unwrap();
            let media = match control {
                Control::Calidad(_) => (f64::from(ancho) * f64::from(alto) * f64::from(fps) * 0.1) as u32,
                Control::Vbr { media, .. } => media,
            };
            unsafe {
                salida.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
                salida.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).unwrap();
                salida.SetUINT32(&MF_MT_AVG_BITRATE, media).unwrap();
                salida.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).unwrap();
                salida.SetUINT64(&MF_MT_FRAME_SIZE, empaquetar(ancho, alto)).unwrap();
                salida.SetUINT64(&MF_MT_FRAME_RATE, empaquetar(fps, 1)).unwrap();
                salida.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, empaquetar(1, 1)).unwrap();
            }
            let flujo = unsafe { escritor.AddStream(&salida) }.unwrap();
            let entrada = unsafe { MFCreateMediaType() }.unwrap();
            unsafe {
                entrada.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
                entrada.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).unwrap();
                entrada.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).unwrap();
                entrada.SetUINT64(&MF_MT_FRAME_SIZE, empaquetar(ancho, alto)).unwrap();
                entrada.SetUINT64(&MF_MT_FRAME_RATE, empaquetar(fps, 1)).unwrap();
                entrada.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, empaquetar(1, 1)).unwrap();
                // De arriba abajo: el paso positivo ahorra dar la vuelta a las filas.
                entrada.SetUINT32(&MF_MT_DEFAULT_STRIDE, ancho * 4).unwrap();
            }
            let parametros = atributos(4);
            unsafe {
                match control {
                    Control::Calidad(q) => {
                        parametros
                            .SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32)
                            .unwrap();
                        parametros.SetUINT32(&CODECAPI_AVEncCommonQuality, q).unwrap();
                    }
                    Control::Vbr { media, pico } => {
                        parametros
                            .SetUINT32(
                                &CODECAPI_AVEncCommonRateControlMode,
                                eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
                            )
                            .unwrap();
                        parametros.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, media).unwrap();
                        parametros.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, pico).unwrap();
                    }
                }
                escritor.SetInputMediaType(flujo, &entrada, &parametros).unwrap();
                escritor.BeginWriting().unwrap();
            }
            Self { escritor, flujo, dura: 10_000_000 / i64::from(fps), via, texturas, siguiente: 0 }
        }

        /// Manda un fotograma RGBA de arriba abajo (en la app vendria ya en BGRA).
        fn mandar(&mut self, rgba: &[u8], ts_ms: u64, i: usize) {
            let bufer = match self.via {
                Via::Memoria | Via::MemoriaConTarjeta => {
                    let bufer = unsafe { MFCreateMemoryBuffer(rgba.len() as u32) }.unwrap();
                    unsafe {
                        let mut p = std::ptr::null_mut();
                        bufer.Lock(&mut p, None, None).unwrap();
                        let destino = std::slice::from_raw_parts_mut(p, rgba.len());
                        for (d, s) in destino.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
                            d[0] = s[2];
                            d[1] = s[1];
                            d[2] = s[0];
                            d[3] = 255;
                        }
                        bufer.Unlock().unwrap();
                        bufer.SetCurrentLength(rgba.len() as u32).unwrap();
                    }
                    bufer
                }
                Via::Textura => {
                    let textura = &self.texturas[i % CICLO];
                    self.siguiente += 1;
                    unsafe {
                        let bufer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, textura, 0, false).unwrap();
                        let plano: IMF2DBuffer = bufer.cast().unwrap();
                        bufer.SetCurrentLength(plano.GetContiguousLength().unwrap()).unwrap();
                        bufer
                    }
                }
            };
            unsafe {
                let muestra = MFCreateSample().unwrap();
                muestra.AddBuffer(&bufer).unwrap();
                muestra.SetSampleTime(ts_ms as i64 * 10_000).unwrap();
                muestra.SetSampleDuration(self.dura).unwrap();
                self.escritor.WriteSample(self.flujo, &muestra).unwrap();
            }
        }

        fn cerrar(self) {
            unsafe { self.escritor.Finalize() }.unwrap();
        }
    }

    /// Las texturas de la via de textura, subidas UNA vez antes de medir.
    fn precargar(via: Via, tarjeta: Option<&Tarjeta>, fuente: Option<&Fuente>, ancho: u32, alto: u32) -> Vec<ID3D11Texture2D> {
        match (via, tarjeta, fuente) {
                (Via::Textura, Some(t), Some(fuente)) => (0..CICLO)
                    .map(|i| {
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
                        let mut textura = None;
                        unsafe { t.dispositivo.CreateTexture2D(&desc, None, Some(&mut textura)) }.unwrap();
                        let textura: ID3D11Texture2D = textura.unwrap();
                        // Se suben antes de empezar: en la app ya estan en la tarjeta (son lo
                        // que da la captura) y pasarlas al codificador es copiar de textura a
                        // textura, sin CPU.
                        let rgba = fuente.foto(i);
                        let mut bgra = vec![0u8; rgba.len()];
                        for (d, s) in bgra.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
                            d[0] = s[2];
                            d[1] = s[1];
                            d[2] = s[0];
                            d[3] = 255;
                        }
                        // Sin `Flush` el codificador lee la textura antes de que llegue la
                        // subida y graba negro (`la_textura_llega_al_codificador`).
                        unsafe {
                            t.contexto.UpdateSubresource(&textura, 0, None, bgra.as_ptr().cast(), ancho * 4, 0);
                            t.contexto.Flush();
                        }
                        textura
                    })
                    .collect(),
                _ => Vec::new(),
            }
    }

    struct EnMarcha {
        escritor: Escritor,
        ruta: PathBuf,
        tiempos: Vec<u64>,
        desde: u64,
    }

    /// El prototipo 2: trozos de cinco segundos con el escritor de Media Foundation.
    fn escritor_mf(fuente: &Fuente, fps: u32, control: Control, via: Via, dir: &Path) -> Gasto {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let tarjeta = (via != Via::Memoria).then(tarjeta);
        let texturas = precargar(via, tarjeta.as_ref(), Some(fuente), fuente.ancho, fuente.alto);
        let mut imagen = ImagenDelAnillo::nueva(fuente.ancho, fuente.alto, None);
        let mut actual: Option<EnMarcha> = None;
        let mut gasto = Gasto::default();
        let mut abrir = Duration::ZERO;
        let mut cerrar = Duration::ZERO;
        let mut numero = 0;
        let (ancho, alto) = (fuente.ancho, fuente.alto);
        let (cpu, pared, fotogramas) = a_tiempo_real(fuente, fps, |foto, ts| {
            drop(imagen.recibir_rgba(foto));
            if actual.as_ref().is_some_and(|m| ts - m.desde >= TROZO_MS) {
                let m = actual.take().unwrap();
                let t = Instant::now();
                m.escritor.cerrar();
                cerrar += t.elapsed();
                gasto.trozos.push((m.ruta, m.tiempos));
            }
            if actual.is_none() {
                let ruta = dir.join(format!("trozo-{numero}.mp4"));
                numero += 1;
                let t = Instant::now();
                let escritor = Escritor::nuevo(&ruta, ancho, alto, fps, control, via, tarjeta.as_ref(), texturas.clone());
                abrir += t.elapsed();
                actual = Some(EnMarcha { escritor, ruta, tiempos: Vec::new(), desde: ts });
            }
            let m = actual.as_mut().unwrap();
            let i = ((ts * u64::from(fps) + 500) / 1000) as usize;
            m.escritor.mandar(actual_de(&imagen), ts - m.desde, i);
            m.tiempos.push(ts);
        });
        let cpu0 = cpu_del_proceso();
        if let Some(m) = actual.take() {
            let t = Instant::now();
            m.escritor.cerrar();
            cerrar += t.elapsed();
            gasto.trozos.push((m.ruta, m.tiempos));
        }
        gasto.cpu = cpu + (cpu_del_proceso() - cpu0);
        gasto.pared = pared;
        gasto.fotogramas = fotogramas;
        gasto.bytes = gasto.trozos.iter().map(|(r, _)| std::fs::metadata(r).map(|m| m.len()).unwrap_or(0)).sum();
        let n = gasto.trozos.len().max(1) as u32;
        gasto.abrir_trozo = abrir / n;
        gasto.cerrar_trozo = cerrar / n;
        gasto
    }

    /// Prototipo 2 frente al de ahora, en 1080p (y lo que pida `WINSHOTX_MEDIDAS`).
    ///
    ///     cargo test --release --lib medir_el_escritor_de_video -- --ignored --nocapture --test-threads=1
    #[test]
    #[ignore = "es un banco de medida: usa el codificador de la tarjeta grafica unos minutos"]
    fn medir_el_escritor_de_video() {
        let raiz = std::env::temp_dir().join("winshotx-anillo-video");
        // COM y Media Foundation encendidos todo el banco: el lector de `fondo_video` los
        // apaga al soltarse, y sin ellos el escritor no abre.
        let _com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let _mf = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) };
        let alto_pedido: u32 = std::env::var("WINSHOTX_ALTO").ok().and_then(|v| v.parse().ok()).unwrap_or(1080);
        let (ancho, alto) = if alto_pedido > 1080 { (3840, 2160) } else { (1920, 1080) };
        let calidad_pedida: u32 = std::env::var("WINSHOTX_CALIDAD").ok().and_then(|v| v.parse().ok()).unwrap_or(70);
        let vias: Vec<Via> = match std::env::var("WINSHOTX_VIA").as_deref() {
            Ok("memoria") => vec![Via::Memoria],
            Ok("tarjeta") => vec![Via::MemoriaConTarjeta],
            Ok("textura") => vec![Via::Textura],
            _ => vec![Via::MemoriaConTarjeta, Via::Textura],
        };
        let mut informe = String::from(
            "| medida | fps | contenido | via | control | QOI MB/s | QOI % nucleo | video MB/s | video % nucleo | veces menos | PSNR dB | entran/salen | abrir/cerrar trozo ms | rescatar 10 s seguido/a la vez ms |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        );
        for contenido in [Contenido::Escritorio, Contenido::Video, Contenido::Paneo] {
            let fuente = Fuente::nueva(ancho, alto, contenido);
            for fps in [15u32, 60] {
                let base = base(&fuente, fps);
                let qoi = qoi(&fuente, fps, &raiz.join("qoi"));
                let media = (f64::from(ancho) * f64::from(alto) * f64::from(fps) * 0.1) as u32;
                for &via in &vias {
                    for control in [Control::Calidad(calidad_pedida), Control::Vbr { media, pico: media * 2 }] {
                        let video = escritor_mf(&fuente, fps, control, via, &raiz.join("mf"));
                        let (psnr, salen, _) = video
                            .trozos
                            .first()
                            .map(|(ruta, tiempos)| {
                                calidad_con(&fuente, fps, ruta, tiempos, (via == Via::Textura).then_some(CICLO))
                            })
                            .unwrap_or((0.0, 0, Vec::new()));
                        let entran = video.trozos.first().map(|(_, t)| t.len()).unwrap_or(0);
                        let (seguido, a_la_vez, _) = rescatar(&video.trozos, &raiz.join("rescate"));
                        let control_txt = match control {
                            Control::Calidad(q) => format!("calidad {q}"),
                            Control::Vbr { media, pico } => format!("VBR {:.1}/{:.1} Mbps", f64::from(media) / 1e6, f64::from(pico) / 1e6),
                        };
                        let linea = format!(
                            "| {ancho}x{alto} | {fps} | {contenido:?} | {via:?} | {control_txt} | {:.2} | {:.0} | {:.2} | {:.0} | {:.1}x | {psnr:.1} | {entran}/{salen} | {:.0}/{:.0} | {:.0}/{:.0} |\n",
                            mb_s(qoi.bytes),
                            nucleos(&qoi, &base),
                            mb_s(video.bytes),
                            nucleos(&video, &base),
                            qoi.bytes as f64 / video.bytes.max(1) as f64,
                            video.abrir_trozo.as_secs_f64() * 1000.0,
                            video.cerrar_trozo.as_secs_f64() * 1000.0,
                            seguido.as_secs_f64() * 1000.0,
                            a_la_vez.as_secs_f64() * 1000.0,
                        );
                        eprint!("{linea}");
                        informe.push_str(&linea);
                        let _ = std::fs::remove_dir_all(raiz.join("mf"));
                    }
                }
            }
        }
        let _ = std::fs::create_dir_all(&raiz);
        std::fs::write(raiz.join(format!("informe-escritor-{alto}-q{calidad_pedida}.md")), &informe).unwrap();
        eprintln!("\n{informe}");
    }

    /// Diagnostico de la via de textura: que le llega de verdad al codificador.
    ///
    ///     cargo test --release --lib la_textura_llega_al_codificador -- --ignored --nocapture
    #[test]
    #[ignore = "usa el codificador de la tarjeta grafica"]
    fn la_textura_llega_al_codificador() {
        use windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA;
        let _com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let _mf = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) };
        let (ancho, alto) = (1280u32, 720u32);
        // Mitad de arriba roja, mitad de abajo azul, en BGRA.
        let mut bgra = vec![0u8; (ancho * alto * 4) as usize];
        for (y, fila) in bgra.chunks_exact_mut(ancho as usize * 4).enumerate() {
            for p in fila.chunks_exact_mut(4) {
                p.copy_from_slice(if y < alto as usize / 2 { &[0, 0, 255, 255] } else { &[255, 0, 0, 255] });
            }
        }
        let raiz = std::env::temp_dir().join("winshotx-anillo-video").join("diag");
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).unwrap();
        for variante in ["update", "update+flush", "inicial"] {
            let t = tarjeta();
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
            let mut textura = None;
            let inicial = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr().cast(), SysMemPitch: ancho * 4, SysMemSlicePitch: 0 };
            unsafe {
                t.dispositivo
                    .CreateTexture2D(&desc, (variante == "inicial").then_some(&inicial as *const _), Some(&mut textura))
                    .unwrap();
            }
            let textura: ID3D11Texture2D = textura.unwrap();
            if variante != "inicial" {
                unsafe { t.contexto.UpdateSubresource(&textura, 0, None, bgra.as_ptr().cast(), ancho * 4, 0) };
            }
            if variante == "update+flush" {
                unsafe { t.contexto.Flush() };
            }
            let ruta = raiz.join(format!("{variante}.mp4"));
            let mut escritor = Escritor::nuevo(
                &ruta,
                ancho,
                alto,
                30,
                Control::Vbr { media: 4_000_000, pico: 8_000_000 },
                Via::Textura,
                Some(&t),
                vec![textura; CICLO],
            );
            for i in 0..30u64 {
                escritor.mandar(&[], i * 33, i as usize);
            }
            escritor.cerrar();
            let mut lector = crate::encode::fondo_video::abrir(&ruta).unwrap();
            let cuadro = lector.siguiente().unwrap().unwrap();
            let px = |x: u32, y: u32| *cuadro.imagen.get_pixel(x, y);
            eprintln!(
                "{variante}: {} bytes, arriba {:?}, abajo {:?}",
                std::fs::metadata(&ruta).unwrap().len(),
                px(ancho / 2, alto / 4),
                px(ancho / 2, alto * 3 / 4)
            );
        }
    }
}
