//! Esquinas redondeadas de verdad. Dibujarlas en CSS sobre una ventana transparente
//! deja un halo negro alrededor; Windows 11 sabe recortarlas él mismo.

#[cfg(windows)]
pub fn rounded_corners(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    let Ok(handle) = window.hwnd() else { return };
    unsafe {
        let hwnd = HWND(handle.0);
        let preference = DWMWCP_ROUND;
        // En Windows 10 este atributo no existe: el error se ignora sin más.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn rounded_corners(_window: &tauri::WebviewWindow) {}

/// La ventana a pelo, como numero: el `HWND` en Windows y 0 en los demas sistemas, donde
/// no hay nada que guardar (las funciones que lo reciben no hacen nada alli).
#[cfg(windows)]
pub fn a_pelo(window: &tauri::WebviewWindow) -> isize {
    window.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

#[cfg(not(windows))]
pub fn a_pelo(_window: &tauri::WebviewWindow) -> isize {
    0
}

/// En Wayland, la ventana a pantalla completa en ese monitor (el numero de GTK, que es el
/// `id` de las pantallas en Wayland: ver `capture::wayland`). Devuelve si lo ha hecho; en X11
/// no hace nada y la ventana se coloca como siempre, con su posicion.
#[cfg(target_os = "linux")]
pub fn pantalla_completa_en(window: &tauri::WebviewWindow, monitor: u32) -> bool {
    use gtk::prelude::*;
    if !crate::platform::xdg::es_wayland() {
        return false;
    }
    let Ok(ventana) = window.gtk_window() else {
        return false;
    };
    let pantalla = GtkWindowExt::screen(&ventana);
    match pantalla {
        Some(pantalla) => ventana.fullscreen_on_monitor(&pantalla, monitor as i32),
        None => ventana.fullscreen(),
    }
    true
}

/// En X11, pide el foco otra vez cuando la ventana escondida ya esta en la pantalla.
///
/// Pedirlo nada mas ensennarla no basta: openbox dejaba el teclado en la ventana de antes, y Esc
/// no cerraba la captura hasta hacer clic en ella. En Wayland el foco no se pide asi.
#[cfg(target_os = "linux")]
pub fn foco_al_aparecer(window: &tauri::WebviewWindow) {
    if crate::platform::xdg::es_wayland() {
        return;
    }
    let ventana = window.clone();
    let _ = window.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gtk_window) = ventana.gtk_window() else {
            return;
        };
        if gtk_window.is_mapped() {
            return;
        }
        let senal = std::rc::Rc::new(std::cell::Cell::new(None));
        let una_vez = senal.clone();
        let id = gtk_window.connect_map_event(move |gtk_window, _| {
            if let Some(id) = una_vez.take() {
                gtk_window.disconnect(id);
            }
            gtk_window.present_with_time(gtk::gdk::ffi::GDK_CURRENT_TIME as u32);
            gtk::glib::Propagation::Proceed
        });
        senal.set(Some(id));
    });
}

/// En X11, que la ventana acabe en su sitio aunque el gestor de ventanas la ponga en otro al
/// aparecer. Se llama despues de `set_position` y ANTES de ensennarla.
///
/// Los gestores de mosaico (bspwm, i3 y compania) no hacen caso del sitio con el que nace una
/// ventana: la mandan al monitor que tiene el foco. Con dos monitores, la captura del segundo
/// salia encima del primero y el segundo se quedaba sin nada que seleccionar (issue #30). A lo
/// que si hacen caso es a que la ventana lo pida cuando ya esta en la pantalla, asi que se pide
/// otra vez al aparecer, y tambien si la mueven en ese primer momento.
///
/// Con tope de veces y de tiempo: si el gestor insiste, manda el, y a partir de ahi quien mueve
/// la ventana es una persona. En Wayland una ventana no elige su sitio, y no se hace nada. Y si
/// ya estaba a la vista tampoco hace falta: ahi `set_position` ya se respeta.
#[cfg(target_os = "linux")]
pub fn en_su_sitio(window: &tauri::WebviewWindow, x: i32, y: i32) {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    const VECES: u32 = 4;
    const PLAZO: std::time::Duration = std::time::Duration::from_millis(600);
    thread_local! {
        /// El ultimo encargo de cada ventana: uno viejo no puede devolverla a su sitio de antes.
        static ENCARGOS: RefCell<HashMap<String, u64>> = RefCell::new(HashMap::new());
    }

    if crate::platform::xdg::es_wayland() {
        return;
    }
    let ventana = window.clone();
    let _ = window.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gtk_window) = ventana.gtk_window() else {
            return;
        };
        let etiqueta = ventana.label().to_string();
        let encargo = ENCARGOS.with(|encargos| {
            let mut encargos = encargos.borrow_mut();
            let numero = encargos.entry(etiqueta.clone()).or_insert(0);
            *numero += 1;
            *numero
        });
        if gtk_window.is_mapped() {
            return;
        }

        let quedan = Rc::new(Cell::new(VECES));
        // Lo ultimo que se pidio, y donde estaba entonces.
        let ultima: Rc<Cell<Option<((i32, i32), (i32, i32))>>> = Rc::new(Cell::new(None));
        let recolocar = move |gtk_window: &gtk::ApplicationWindow| {
            let vigente = ENCARGOS.with(|encargos| encargos.borrow().get(&etiqueta) == Some(&encargo));
            if !vigente || quedan.get() == 0 || !gtk_window.is_mapped() {
                return;
            }
            let Some(suya) = gtk_window.window() else {
                return;
            };
            // GTK cuenta en pixeles logicos, y aqui llegan fisicos.
            let escala = gtk_window.scale_factor().max(1);
            let pedido = (x / escala, y / escala);
            // `origin` se lo pregunta al servidor: es donde esta ahora el contenido, sin el
            // borde que le ponga el gestor.
            let (_, en_x, en_y) = suya.origin();
            let Some(pide) = siguiente_sitio(pedido, (en_x, en_y), ultima.get()) else {
                return;
            };
            quedan.set(quedan.get() - 1);
            ultima.set(Some((pide, (en_x, en_y))));
            gtk_window.move_(pide.0, pide.1);
        };

        let movida = Rc::new(Cell::new(None));
        let aparecida = Rc::new(Cell::new(None));
        movida.set(Some(gtk_window.connect_configure_event({
            let recolocar = recolocar.clone();
            move |gtk_window, _| {
                recolocar(gtk_window);
                false
            }
        })));
        let (al_aparecer, al_mover) = (aparecida.clone(), movida);
        aparecida.set(Some(gtk_window.connect_map_event(move |gtk_window, _| {
            recolocar(gtk_window);
            // El plazo cuenta desde que se ve, y al acabar no queda nada escuchando.
            if let Some(id) = al_aparecer.take() {
                gtk_window.disconnect(id);
                let (gtk_window, al_mover) = (gtk_window.clone(), al_mover.clone());
                gtk::glib::timeout_add_local_once(PLAZO, move || {
                    if let Some(id) = al_mover.take() {
                        gtk_window.disconnect(id);
                    }
                });
            }
            gtk::glib::Propagation::Proceed
        })));
    });
}

/// Que sitio hay que pedirle al gestor para que el contenido, que esta en `esta`, acabe en
/// `quiere`; `None` si no hay nada que pedir. `ultima` es lo ultimo que se pidio y donde estaba
/// la ventana al pedirlo.
///
/// Lo primero es pedir el sitio tal cual. Si el gestor cumple pero cuenta desde el borde que le
/// pone a la ventana (bspwm 0.9.9), el contenido queda corrido lo que mide ese borde, y se pide
/// otra vez descontandolo. Si no se ha movido desde que se pidio, o todavia no lo ha atendido o no
/// quiere: insistir no arregla ninguna de las dos.
#[cfg(any(target_os = "linux", test))]
fn siguiente_sitio(
    quiere: (i32, i32),
    esta: (i32, i32),
    ultima: Option<((i32, i32), (i32, i32))>,
) -> Option<(i32, i32)> {
    /// Mas que esto no es un borde: es que la han puesto en otro sitio.
    const BORDE: i32 = 32;
    if esta == quiere {
        return None;
    }
    let Some((pidio, estaba)) = ultima else {
        return Some(quiere);
    };
    if esta == estaba {
        return None;
    }
    let (falta_x, falta_y) = (quiere.0 - esta.0, quiere.1 - esta.1);
    if falta_x.abs() <= BORDE && falta_y.abs() <= BORDE {
        Some((pidio.0 + falta_x, pidio.1 + falta_y))
    } else {
        Some(quiere)
    }
}

#[cfg(test)]
mod pruebas_del_sitio {
    use super::siguiente_sitio;

    /// La issue #30: la del segundo monitor nace encima del primero, y bspwm 0.9.9 la coloca
    /// contando su borde de 2 px.
    #[test]
    fn se_pide_otra_vez_y_se_descuenta_el_borde() {
        let quiere = (1600, 0);
        let pide = siguiente_sitio(quiere, (0, 0), None).unwrap();
        assert_eq!(pide, quiere);
        // El gestor la pone en su monitor, con el contenido corrido lo que mide el borde.
        let otra = siguiente_sitio(quiere, (1602, 2), Some((pide, (0, 0)))).unwrap();
        assert_eq!(otra, (1598, -2));
        assert_eq!(siguiente_sitio(quiere, quiere, Some((otra, (1602, 2)))), None);
    }

    #[test]
    fn la_que_ya_esta_en_su_sitio_no_se_toca() {
        assert_eq!(siguiente_sitio((0, 0), (0, 0), None), None);
    }

    /// Si no se ha movido desde que se pidio, no se insiste ni se pide un sitio inventado.
    #[test]
    fn con_un_gestor_que_no_hace_caso_no_se_insiste() {
        assert_eq!(siguiente_sitio((1600, 0), (0, 0), Some(((1600, 0), (0, 0)))), None);
        assert_eq!(siguiente_sitio((0, 0), (0, 24), Some(((0, 0), (0, 24)))), None);
    }

    /// Movida lejos despues de pedirlo: se vuelve a pedir el sitio, sin descontar nada.
    #[test]
    fn si_la_llevan_a_otro_monitor_se_pide_el_sitio_entero() {
        assert_eq!(siguiente_sitio((1600, 0), (100, 40), Some(((1598, -2), (1602, 2)))), Some((1600, 0)));
    }
}

/// Que la barra de titulo de Wayland siga al titulo de la ventana.
///
/// Alli la barra la monta tao con el titulo con el que nace la ventana, y lo que se le cambia
/// despues no le llega: la bienvenida salia titulada «winshotx · ajustes».
#[cfg(target_os = "linux")]
pub fn titulo_al_dia(window: &tauri::WebviewWindow) {
    let ventana = window.clone();
    let _ = window.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gtk_window) = ventana.gtk_window() else {
            return;
        };
        gtk_window.connect_title_notify(|gtk_window| {
            let cabecera = gtk_window
                .titlebar()
                .and_then(|barra| barra.downcast::<gtk::EventBox>().ok())
                .and_then(|caja| caja.child())
                .and_then(|hijo| hijo.downcast::<gtk::HeaderBar>().ok());
            if let Some(cabecera) = cabecera {
                cabecera.set_title(gtk_window.title().as_deref());
            }
        });
    });
}

/// Una ventana que no coge el foco JAMAS, ni al mostrarse ni al hacerle clic encima.
///
/// El `.focused(false)` del constructor solo vale para el primer momento: en cuanto se
/// esconde y se vuelve a mostrar, `ShowWindow` la activa como a cualquier otra. Para la
/// cuenta atras eso no es un detalle estetico, es lo unico que decide si la funcion sirve:
/// el temporizador existe para fotografiar un menu abierto, y robarle el foco al menu lo
/// cierra, que es exactamente lo que veniamos a evitar. `WS_EX_NOACTIVATE` se lo prohibe
/// a Windows, y `WS_EX_TOOLWINDOW` la deja fuera de Alt+Tab.
///
/// **Y se quedan puestos.** Hasta el 14-nov-2026 se escribían una vez, y tao los borraba en
/// el primer `show()` o `hide()` de Tauri (reescribe el estilo extendido entero cada vez):
/// de la segunda cuenta atrás en adelante, la ventana volvía a poder quitar el foco y a
/// llevar la marca de ventana de la app. Ahora los mantiene el vigilante de `guardia`.
#[cfg(windows)]
pub fn never_focus(window: &tauri::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;

    crate::platform::guardia::fuera_de_la_lista(window, WS_EX_NOACTIVATE.0, false);
}

#[cfg(not(windows))]
pub fn never_focus(_window: &tauri::WebviewWindow) {}

/// Mueve la ventana a ese punto y la ensenna, de una sola vez y sin activarla.
///
/// Es para los overlays, que esperan aparcados fuera de las pantallas a tener su imagen:
/// en el momento de aparecer cada llamada a Windows cuenta, y `set_position` mas `show`
/// eran dos, cada una con su vuelta por el compositor. `SWP_NOACTIVATE` porque el foco se
/// le da aparte y solo a la ventana de la pantalla del raton. Devuelve `false` si no ha
/// podido, para que quien llama use el camino normal.
///
/// **Tauri no se entera de que la ventana se ve.** Sigue creyendo que esta escondida, y su
/// `hide()` compara con lo que cree y no hace nada: la ventana se queda en pantalla. Quien
/// la ensenne asi, o llama a `show()` despues para ponerle al dia (los overlays), o la
/// esconde con [`esconder_hwnd`] (la miniatura, que no puede llamar a `show()` porque
/// cogeria el foco). Paso con la miniatura de la 0.4.0: las cartas se iban y el recuadro se
/// quedaba.
#[cfg(windows)]
pub fn colocar_y_ensennar(window: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
    let Ok(handle) = window.hwnd() else { return false };
    colocar_y_ensennar_hwnd(handle.0 as isize, x, y)
}

/// Lo mismo, sobre una ventana de Windows a pelo, para poder probarlo.
#[cfg(windows)]
pub fn colocar_y_ensennar_hwnd(ventana: isize, x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    unsafe {
        SetWindowPos(
            HWND(ventana as *mut core::ffi::c_void),
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
        )
        .is_ok()
    }
}

/// Esconde la ventana por el mismo camino por el que la ensenna [`colocar_y_ensennar`]:
/// directamente con Windows, sin pasar por lo que Tauri cree. Quien llama hace despues el
/// `hide()` de Tauri, que no hace nada si Tauri ya la creia escondida y la pone al dia si no.
///
/// Recibe la ventana a pelo y no un `WebviewWindow` a proposito: sacar el `hwnd()` de una
/// ventana de Tauri desde otro hilo es una pregunta que espera sin plazo (trampa 34), y la
/// miniatura se esconde desde los hilos de sus ordenes.
#[cfg(windows)]
pub fn esconder_hwnd(ventana: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

    // Lo que devuelve es si se veia antes, no si ha ido bien: no hay nada que mirar.
    let _ = unsafe { ShowWindow(HWND(ventana as *mut core::ffi::c_void), SW_HIDE) };
}

#[cfg(not(windows))]
pub fn esconder_hwnd(_ventana: isize) {}

/// Si alguien la ha minimizado. Un `show()` no la devuelve: la enseña minimizada, en
/// ningún sitio que se vea.
#[cfg(windows)]
pub fn minimizada(ventana: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;

    ventana != 0 && unsafe { IsIconic(HWND(ventana as *mut core::ffi::c_void)) }.as_bool()
}

#[cfg(not(windows))]
pub fn minimizada(_ventana: isize) -> bool {
    false
}

/// La ventana que esta delante ahora mismo (la que recibe el teclado), o 0 si no hay.
#[cfg(windows)]
pub fn primer_plano() -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow() }.0 as isize
}

#[cfg(not(windows))]
pub fn primer_plano() -> isize {
    0
}

/// La clase de una ventana de Windows («Shell_TrayWnd» es la barra de tareas), para el
/// registro: dice quien se ha quedado delante sin tener que adivinarlo.
#[cfg(windows)]
pub fn clase_de(ventana: isize) -> String {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    if ventana == 0 {
        return "ninguna".into();
    }
    let mut texto = [0u16; 128];
    let largo = unsafe { GetClassNameW(HWND(ventana as *mut core::ffi::c_void), &mut texto) };
    String::from_utf16_lossy(&texto[..largo.max(0) as usize])
}

#[cfg(not(windows))]
pub fn clase_de(_ventana: isize) -> String {
    String::new()
}

/// Le devuelve el foco del teclado a la ventana de arriba, que se lo pasa a su pagina.
///
/// Solo vale desde el hilo de la ventana (el principal) y con la app delante. Sirve para
/// que Tauri vuelva a saber que la ventana tiene el foco despues de que el navegador de
/// dentro se lo llevara por su cuenta: sin eso, Tauri ya no avisa cuando lo pierde de verdad.
#[cfg(windows)]
pub fn devolver_el_foco(ventana: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

    let _ = unsafe { SetFocus(Some(HWND(ventana as *mut core::ffi::c_void))) };
}

#[cfg(not(windows))]
pub fn devolver_el_foco(_ventana: isize) {}

/// Deja la ventana fuera de lo que se graba, sin esconderla.
///
/// `WDA_EXCLUDEFROMCAPTURE` le dice al compositor de Windows que, para quien fotografia o
/// graba la pantalla, esa ventana no esta: quien esta delante la sigue viendo y la sigue
/// pulsando, y en el video sale lo que hay detras. Es lo mismo que hacen las aplicaciones
/// de videollamada para que su propia ventana no se cuele al compartir pantalla.
///
/// Existe desde Windows 10 2004. En uno mas viejo la llamada falla, se devuelve `false` y
/// la ventana se queda como estaba, que es exactamente lo de antes.
#[cfg(windows)]
pub fn fuera_de_la_captura(window: &tauri::WebviewWindow, fuera: bool) -> bool {
    let Ok(handle) = window.hwnd() else { return false };
    return fuera_de_la_captura_hwnd(handle.0 as isize, fuera);
}

/// Aparta la ventana de la vista del compositor (`DWMWA_CLOAK`) sin esconderla, o la devuelve.
///
/// Es para los overlays aparcados entre captura y captura (issue #20). Aparcados fuera de las
/// pantallas no los ve nadie, pero para Windows siguen siendo ventanas visibles con su título,
/// y Discord listaba una «aplicación» winshotx por pantalla al elegir qué compartir, con la
/// foto de la última captura en la miniatura. Una ventana apartada es lo que Windows hace con
/// las de otro escritorio virtual: sigue viva (no se duerme, que es por lo que se aparcan en
/// vez de esconderse, ver `close_overlays`), y los selectores de compartir la dejan fuera.
/// WebRTC, que es lo que usan Discord y los navegadores, lo mira en
/// `WindowCaptureHelperWin::IsWindowCloaked` (comprobado en su código el 25-nov-2026).
#[cfg(windows)]
pub fn apartada_de_la_vista(window: &tauri::WebviewWindow, apartada: bool) -> bool {
    let Ok(handle) = window.hwnd() else { return false };
    apartada_de_la_vista_hwnd(handle.0 as isize, apartada)
}

#[cfg(not(windows))]
pub fn apartada_de_la_vista(_window: &tauri::WebviewWindow, _apartada: bool) -> bool {
    false
}

/// Lo mismo, sobre una ventana de Windows a pelo, para poder probarlo.
#[cfg(windows)]
pub fn apartada_de_la_vista_hwnd(ventana: isize, apartada: bool) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};

    let valor = BOOL::from(apartada);
    unsafe {
        DwmSetWindowAttribute(
            HWND(ventana as *mut core::ffi::c_void),
            DWMWA_CLOAK,
            (&raw const valor).cast(),
            std::mem::size_of_val(&valor) as u32,
        )
    }
    .is_ok()
}

/// Lo mismo, sobre una ventana de Windows a pelo. Va aparte para poder probarlo: crear un
/// `WebviewWindow` en una prueba significa levantar media aplicacion, y una ventana del
/// sistema son tres lineas.
#[cfg(windows)]
pub fn fuera_de_la_captura_hwnd(ventana: isize, fuera: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    let hwnd = HWND(ventana as *mut core::ffi::c_void);
    let afinidad = if fuera { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let hecho = unsafe { SetWindowDisplayAffinity(hwnd, afinidad) }.is_ok();
    if hecho {
        let mut fuera_ahora = FUERA_DEL_VIDEO.lock();
        fuera_ahora.retain(|&v| v != ventana);
        if fuera {
            fuera_ahora.push(ventana);
        }
    }
    return hecho;
}

/// Si Windows tiene la ventana a la vista (aunque este aparcada fuera de las pantallas).
///
/// Para no cambiarle la afinidad a una escondida: al empezar y al parar una grabacion se le
/// cambiaba al menu de la bandeja y a la miniatura escondidos, y en su ultimo sitio salia un
/// recuadro en blanco que solo se iba al volver a ensennar la ventana (issue #15, 16-nov:
/// «no matter how I stop, it shows the blank shape»; y la miniatura blanca de Munito grabando).
/// Las que se ensennan ya ponen la suya justo antes, asi que a una escondida no le hace falta.
#[cfg(windows)]
pub fn a_la_vista(ventana: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    ventana != 0 && unsafe { IsWindowVisible(HWND(ventana as *mut core::ffi::c_void)) }.as_bool()
}

#[cfg(not(windows))]
pub fn a_la_vista(_ventana: isize) -> bool {
    false
}

/// Las ventanas de winshotx que ahora mismo no salen en lo que se graba (`fuera_de_la_captura`).
///
/// Lo que se hace ENCIMA de ellas tampoco es del video: desde el 16-nov se puede capturar
/// grabando, y los clics de arrastrar la seleccion entraban como clics del tutorial (zoom,
/// aros y sonido de clic al exportar), y Ctrl+S como un atajo con su pastilla.
#[cfg(windows)]
static FUERA_DEL_VIDEO: parking_lot::Mutex<Vec<isize>> = parking_lot::Mutex::new(Vec::new());

/// La ventana de arriba del todo de la que cuelga esta (las paginas de WebView2 son hijas).
#[cfg(windows)]
fn raiz(ventana: windows::Win32::Foundation::HWND) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
    unsafe { GetAncestor(ventana, GA_ROOT) }.0 as isize
}

/// Si en ese punto del escritorio hay una ventana de winshotx que no sale en el video.
#[cfg(windows)]
pub fn punto_fuera_del_video(x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::WindowFromPoint;
    let debajo = unsafe { WindowFromPoint(POINT { x, y }) };
    if debajo.0.is_null() {
        return false;
    }
    let raiz = raiz(debajo);
    FUERA_DEL_VIDEO.lock().contains(&raiz)
}

/// Si la ventana que tiene el teclado es una de winshotx que no sale en el video.
#[cfg(windows)]
pub fn delante_fuera_del_video() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let delante = unsafe { GetForegroundWindow() };
    if delante.0.is_null() {
        return false;
    }
    let raiz = raiz(delante);
    FUERA_DEL_VIDEO.lock().contains(&raiz)
}

#[cfg(not(windows))]
pub fn fuera_de_la_captura(_window: &tauri::WebviewWindow, _fuera: bool) -> bool {
    false
}

// Fuera de Windows ninguna ventana se puede sacar de lo que se graba, asi que no hay ninguna
// «fuera del video»: lo que se hace encima de una ventana de winshotx sale en el video igual
// que la ventana.
#[cfg(not(windows))]
pub fn punto_fuera_del_video(_x: i32, _y: i32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn delante_fuera_del_video() -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowDisplayAffinity, IsWindowVisible,
        WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_EX_STYLE, WS_POPUP,
    };

    /// Una ventana de verdad, de la clase que ya trae Windows, y fuera de todas las
    /// pantallas para que no la vea nadie mientras corren las pruebas.
    fn ventana_de_prueba() -> isize {
        let clase: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(clase.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                -20_000,
                -20_000,
                40,
                20,
                None,
                None,
                None,
                None,
            )
        }
        .expect("no se ha podido crear la ventana de prueba");
        hwnd.0 as isize
    }

    fn afinidad(ventana: isize) -> u32 {
        let mut valor = 0u32;
        unsafe {
            GetWindowDisplayAffinity(HWND(ventana as *mut core::ffi::c_void), &mut valor)
                .expect("no se ha podido leer la afinidad");
        }
        valor
    }

    /// Que Windows acepte la orden es lo unico que no se puede saber leyendo el codigo: en
    /// una version vieja, o en una ventana que no la admita, `SetWindowDisplayAffinity`
    /// devuelve error y el menu seguiria saliendo en el video sin que nadie se entere.
    #[test]
    fn la_ventana_se_puede_sacar_de_la_captura_y_devolver() {
        let ventana = ventana_de_prueba();
        assert!(
            fuera_de_la_captura_hwnd(ventana, true),
            "Windows no ha aceptado sacar la ventana de la captura"
        );
        assert_eq!(afinidad(ventana), WDA_EXCLUDEFROMCAPTURE.0);

        assert!(fuera_de_la_captura_hwnd(ventana, false));
        assert_eq!(
            afinidad(ventana),
            WDA_NONE.0,
            "tiene que volver a poder fotografiarse cuando ya no se graba"
        );

        unsafe {
            let _ = DestroyWindow(HWND(ventana as *mut core::ffi::c_void));
        }
    }

    fn se_ve(ventana: isize) -> bool {
        unsafe { IsWindowVisible(HWND(ventana as *mut core::ffi::c_void)) }.as_bool()
    }

    /// La miniatura de la 0.4.0 se quedaba en pantalla, vacía, al irse su última carta: se
    /// enseñaba con `colocar_y_ensennar` y se escondía con el `hide()` de Tauri, que no la
    /// veía visible y no hacía nada. Lo que se enseña por ese camino se esconde por este.
    /// Fuera de todas las pantallas, para que no aparezca nada mientras corre.
    #[test]
    fn lo_que_se_ensenna_por_fuera_de_tauri_se_esconde() {
        let ventana = ventana_de_prueba();
        assert!(!se_ve(ventana), "la ventana de prueba nace escondida");

        assert!(colocar_y_ensennar_hwnd(ventana, -20_000, -20_000));
        assert!(se_ve(ventana), "colocar_y_ensennar tiene que enseñarla");

        esconder_hwnd(ventana);
        assert!(!se_ve(ventana), "esconder tiene que quitarla de verdad");

        // Y otra vuelta, que la miniatura sale y se va muchas veces con la misma ventana.
        assert!(colocar_y_ensennar_hwnd(ventana, -20_000, -20_000));
        assert!(se_ve(ventana));
        esconder_hwnd(ventana);
        assert!(!se_ve(ventana));

        unsafe {
            let _ = DestroyWindow(HWND(ventana as *mut core::ffi::c_void));
        }
    }

    /// Si el compositor la tiene apartada (`DWMWA_CLOAKED`), que es lo que miran los
    /// selectores de «compartir una ventana» para dejarla fuera de su lista.
    fn apartada(ventana: isize) -> bool {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        let mut valor = 0u32;
        unsafe {
            DwmGetWindowAttribute(
                HWND(ventana as *mut core::ffi::c_void),
                DWMWA_CLOAKED,
                (&raw mut valor).cast(),
                std::mem::size_of::<u32>() as u32,
            )
            .expect("no se ha podido preguntar al compositor");
        }
        valor != 0
    }

    /// La issue #20: Discord listaba una «aplicación» winshotx por pantalla, que eran los
    /// overlays aparcados entre captura y captura: visibles para Windows, con su título y sin
    /// apartar. WebRTC (y con él Discord y los navegadores) quita de la lista las ventanas
    /// apartadas por el compositor, así que aparcada tiene que estarlo; y enseñada, ya no.
    /// La ventana se enseña fuera de todas las pantallas, como un overlay aparcado.
    #[test]
    fn la_ventana_aparcada_no_sale_al_compartir_pantalla() {
        let ventana = ventana_de_prueba();
        assert!(colocar_y_ensennar_hwnd(ventana, -20_000, -20_000));
        assert!(!apartada(ventana), "una ventana recién enseñada no está apartada");

        assert!(
            apartada_de_la_vista_hwnd(ventana, true),
            "Windows no ha aceptado apartar la ventana"
        );
        assert!(apartada(ventana), "aparcada, el compositor tiene que tenerla apartada");
        assert!(se_ve(ventana), "y sigue viva para Windows: no se esconde, que eso la dormía");

        assert!(apartada_de_la_vista_hwnd(ventana, false));
        assert!(!apartada(ventana), "para enseñarse en su pantalla tiene que volver");

        esconder_hwnd(ventana);
        unsafe {
            let _ = DestroyWindow(HWND(ventana as *mut core::ffi::c_void));
        }
    }
}
