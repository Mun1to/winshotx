//! La cola entre la captura y quien escribe la grabacion, con un tope de memoria (issue #34).
//!
//! Hasta la 0.6.7 era un canal sin tope: con el disco o el procesador ocupados, lo que no daba
//! tiempo a escribir se quedaba en memoria (a 1080p y 60 fps, hasta medio giga por segundo) y
//! el ordenador entero iba a tirones. Con la cola llena la captura espera, el sistema deja de
//! mandarle fotogramas y es el video el que pierde alguno, que es lo que tiene que perderse.
//!
//! El tope cuenta memoria y no fotogramas porque uno entero en 4K son 33 MB y uno en el que
//! solo se ha movido el raton, unos pocos kilobytes: contarlos igual pararia la captura sin
//! motivo cada vez que el disco se atraganta un momento.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

/// Lo que puede esperar en memoria: 32 fotogramas enteros a 1080p, 8 en 4K.
pub const TOPE: u64 = 256 * 1024 * 1024;

/// Lo que ocupa en memoria algo que va en la cola.
pub trait Peso {
    fn peso(&self) -> u64;
}

#[derive(Default)]
struct EnVuelo {
    /// Lo que hay esperando, y si ya no queda nadie para leerlo.
    estado: Mutex<(u64, bool)>,
    hueco: Condvar,
}

/// El lado de la captura.
pub enum Entrega<T> {
    /// El anillo: vacia la cola entera en cada vuelta y junta lo que haya, asi que no crece.
    SinTope(Sender<T>),
    /// La grabacion: si no cabe, espera.
    ConTope(Entrada<T>),
}

pub struct Entrada<T> {
    salida: Sender<T>,
    en_vuelo: Arc<EnVuelo>,
    tope: u64,
}

/// El lado de quien escribe.
pub struct Llegada<T: Peso> {
    receiver: Receiver<T>,
    en_vuelo: Arc<EnVuelo>,
}

pub fn con_tope<T: Peso>(tope: u64) -> (Entrega<T>, Llegada<T>) {
    let (salida, receiver) = std::sync::mpsc::channel();
    let en_vuelo = Arc::new(EnVuelo::default());
    (
        Entrega::ConTope(Entrada { salida, en_vuelo: en_vuelo.clone(), tope }),
        Llegada { receiver, en_vuelo },
    )
}

impl<T> From<Sender<T>> for Entrega<T> {
    fn from(sender: Sender<T>) -> Self {
        Self::SinTope(sender)
    }
}

// A mano, porque `derive` pediria que el fotograma se pudiera clonar.
impl<T> Clone for Entrega<T> {
    fn clone(&self) -> Self {
        match self {
            Self::SinTope(sender) => Self::SinTope(sender.clone()),
            Self::ConTope(e) => Self::ConTope(Entrada {
                salida: e.salida.clone(),
                en_vuelo: e.en_vuelo.clone(),
                tope: e.tope,
            }),
        }
    }
}

impl<T: Peso> Entrega<T> {
    /// Devuelve false si ya no queda nadie al otro lado: la grabacion se esta cerrando.
    pub fn send(&self, cosa: T) -> bool {
        match self {
            Self::SinTope(sender) => sender.send(cosa).is_ok(),
            Self::ConTope(e) => {
                let peso = cosa.peso();
                {
                    let mut estado = e.en_vuelo.estado.lock();
                    // Con la cola vacia entra siempre, aunque el solo pase del tope.
                    while !estado.1 && estado.0 > 0 && estado.0 + peso > e.tope {
                        e.en_vuelo.hueco.wait(&mut estado);
                    }
                    if estado.1 {
                        return false;
                    }
                    estado.0 += peso;
                }
                e.salida.send(cosa).is_ok()
            }
        }
    }
}

impl<T: Peso> Llegada<T> {
    pub fn recv_timeout(&self, espera: Duration) -> Result<T, RecvTimeoutError> {
        let cosa = self.receiver.recv_timeout(espera)?;
        self.en_vuelo.estado.lock().0 -= cosa.peso();
        self.en_vuelo.hueco.notify_all();
        Ok(cosa)
    }
}

impl<T: Peso> Drop for Llegada<T> {
    /// Si quien escribe se va (acabo, o un error), la captura no puede quedarse esperando sitio.
    fn drop(&mut self) {
        self.en_vuelo.estado.lock().1 = true;
        self.en_vuelo.hueco.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Caja(u64);

    impl Peso for Caja {
        fn peso(&self) -> u64 {
            self.0
        }
    }

    #[test]
    fn la_cola_no_pasa_del_tope_y_no_pierde_nada() {
        let (entrega, llegada) = con_tope::<Caja>(100);
        let mandados = Arc::new(AtomicU64::new(0));
        let cuenta = mandados.clone();
        let captura = std::thread::spawn(move || {
            for _ in 0..50 {
                assert!(entrega.send(Caja(30)));
                cuenta.fetch_add(1, Ordering::SeqCst);
            }
        });
        let mut recibidos = 0u64;
        while let Ok(caja) = llegada.recv_timeout(Duration::from_secs(5)) {
            // Un escritor lento: la captura nunca se le adelanta mas de lo que cabe (tres de
            // 30 en 100, mas el que acaba de salir de la cola).
            std::thread::sleep(Duration::from_millis(2));
            recibidos += 1;
            assert!(llegada.en_vuelo.estado.lock().0 <= 100);
            assert!(mandados.load(Ordering::SeqCst) <= recibidos + 4);
            drop(caja);
        }
        captura.join().unwrap();
        assert_eq!(recibidos, 50);
    }

    #[test]
    fn uno_mas_grande_que_el_tope_entra_solo() {
        let (entrega, llegada) = con_tope::<Caja>(10);
        assert!(entrega.send(Caja(500)));
        assert_eq!(llegada.recv_timeout(Duration::from_secs(1)).unwrap().0, 500);
        assert!(entrega.send(Caja(500)));
    }

    #[test]
    fn si_quien_escribe_se_va_la_captura_no_se_queda_colgada() {
        let (entrega, llegada) = con_tope::<Caja>(10);
        assert!(entrega.send(Caja(10)));
        let captura = std::thread::spawn(move || entrega.send(Caja(10)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!captura.is_finished(), "tenia que estar esperando sitio");
        drop(llegada);
        assert!(!captura.join().unwrap());
    }

    #[test]
    fn al_soltar_la_captura_quien_escribe_acaba_lo_que_queda() {
        let (entrega, llegada) = con_tope::<Caja>(100);
        assert!(entrega.send(Caja(1)));
        assert!(entrega.send(Caja(2)));
        drop(entrega);
        assert_eq!(llegada.recv_timeout(Duration::from_secs(1)).unwrap().0, 1);
        assert_eq!(llegada.recv_timeout(Duration::from_secs(1)).unwrap().0, 2);
        assert!(matches!(
            llegada.recv_timeout(Duration::from_secs(1)),
            Err(RecvTimeoutError::Disconnected)
        ));
    }
}
