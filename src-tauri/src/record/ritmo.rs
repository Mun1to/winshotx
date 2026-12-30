//! Que fotogramas entran en la grabacion y con que hora (issue #34).
//!
//! Windows entrega fotogramas cuando la pantalla cambia, al ritmo de la pantalla y no al que
//! se pidio. Hasta la 0.6.7 se dejaba pasar uno si habian pasado `1000 / fps - 1` milisegundos
//! desde el anterior, contados cuando LLEGABA. Eso tiene dos fallos:
//!
//! - **En una pantalla que no va a un multiplo de lo pedido se perdian fotogramas para
//!   siempre.** A 144 Hz llega uno cada 6,9 ms: el segundo (13,9) no llegaba a 15 y habia que
//!   esperar al tercero (20,8), asi que pedir 60 daba 48. A 75 Hz daba 37,5.
//! - **A 60 Hz bastaba con que uno llegara un poco pronto** (el hilo de la captura no siempre
//!   despierta a la misma hora) para tirarlo, y se veia un tiron de 33 ms.
//!
//! Aqui se lleva una rejilla: cada fotograma que entra dice cuando toca el siguiente contando
//! desde cuando TOCABA, no desde cuando llego, y lo que uno se retrasa lo recupera el que viene.

/// La rejilla de los fotogramas de una grabacion. Los tiempos van en microsegundos.
#[derive(Debug, Clone)]
pub struct Ritmo {
    paso: u64,
    toca: Option<u64>,
}

impl Ritmo {
    /// `fps` 0 es «todos».
    pub fn nuevo(fps: u32) -> Self {
        Self { paso: if fps == 0 { 0 } else { 1_000_000 / u64::from(fps) }, toca: None }
    }

    /// Si el fotograma que salio en pantalla en ese instante hace falta. Mirar no cuenta: el
    /// que al final no se guarda (porque no cambio nada) no gasta su turno.
    pub fn toca(&self, t: u64) -> bool {
        // Se acepta un cuarto de paso antes de tiempo: es lo que baila una pantalla de verdad,
        // y a 144 Hz deja entrar el que cae mas cerca del turno.
        self.toca.is_none_or(|toca| t + self.paso / 4 >= toca)
    }

    /// Ese fotograma se ha entregado.
    pub fn entregado(&mut self, t: u64) {
        self.toca = Some(match self.toca {
            // Con un paso entero de retraso no hay nada que recuperar (la pantalla estaba
            // quieta, o la grabacion en pausa): se empieza a contar desde aqui. Si no, tras un
            // minuto quieto entrarian todos de golpe hasta «ponerse al dia».
            Some(toca) if t < toca + self.paso => toca + self.paso,
            _ => t + self.paso,
        });
    }
}

/// La hora de cada fotograma: cuando salio en pantalla, en milisegundos de grabacion.
///
/// Se marcaban con la hora a la que llegaban a este programa, que es siempre despues de verse.
/// El raton se apunta con la hora a la que se mira, asi que en el video la pantalla iba por
/// detras del puntero y de los clics.
#[derive(Debug, Default, Clone)]
pub struct Horas {
    ultima: Option<u64>,
}

impl Horas {
    /// `visto_ms` es desde el cero de la grabacion, con las pausas dentro. Nunca repite ni va
    /// hacia atras: al volver de una pausa puede llegar uno que salio en pantalla antes de
    /// reanudar, y un codificador de video no admite dos con la misma hora.
    pub fn marcar(&mut self, visto_ms: u64, en_pausa_ms: u64) -> u64 {
        let ts = visto_ms.saturating_sub(en_pausa_ms);
        let ts = self.ultima.map_or(ts, |ultima| ts.max(ultima + 1));
        self.ultima = Some(ts);
        ts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los que entran de una pantalla que da un fotograma en cada uno de esos instantes.
    fn entran(fps: u32, instantes: impl Iterator<Item = u64>) -> Vec<u64> {
        let mut ritmo = Ritmo::nuevo(fps);
        instantes
            .filter(|&t| {
                let si = ritmo.toca(t);
                if si {
                    ritmo.entregado(t);
                }
                si
            })
            .collect()
    }

    /// Lo que hacia la 0.6.7: `1000 / fps - 1` milisegundos enteros desde el anterior.
    fn entraban(fps: u64, instantes: impl Iterator<Item = u64>) -> usize {
        let minimo = 1000 / fps - 1;
        let mut ultimo: Option<u64> = None;
        instantes
            .filter(|&t| {
                let si = ultimo.is_none_or(|u| (t - u) / 1000 >= minimo);
                if si {
                    ultimo = Some(t);
                }
                si
            })
            .count()
    }

    fn pantalla(hz: u64, segundos: u64) -> impl Iterator<Item = u64> {
        (0..hz * segundos).map(move |i| i * 1_000_000 / hz)
    }

    #[test]
    fn en_cualquier_pantalla_salen_los_fotogramas_pedidos() {
        for hz in [60, 75, 90, 100, 120, 144, 165, 240] {
            for fps in [24u32, 30, 60] {
                let n = entran(fps, pantalla(hz, 10)).len() as i64;
                assert!((n - i64::from(fps) * 10).abs() <= 2, "{fps} fps a {hz} Hz: {n} en 10 s");
            }
        }
        // Y esto es lo que daba antes, para que se vea que la prueba distingue.
        assert_eq!(entraban(60, pantalla(144, 10)), 480);
        assert_eq!(entraban(60, pantalla(75, 10)), 375);
    }

    #[test]
    fn que_uno_llegue_un_poco_pronto_no_lo_tira() {
        // 60 Hz con la hora bailando hasta 3 ms, siempre igual.
        let baile = |i: u64| (i * 7919) % 6_000;
        let t = || (0..600u64).map(move |i| 10_000 + i * 16_667 + baile(i));
        assert_eq!(entran(60, t()).len(), 600);
        assert!(entraban(60, t()) < 560, "con la regla de antes se perdian: {}", entraban(60, t()));
    }

    #[test]
    fn tras_un_rato_quieto_no_entran_de_golpe() {
        // Un segundo quieto y luego 144 Hz seguidos: en el segundo siguiente, 60 y no 120.
        let t = std::iter::once(0).chain((0..144).map(|i| 1_000_000 + i * 6_944));
        let n = entran(60, t).len();
        assert!((60..=63).contains(&n), "{n}");
    }

    #[test]
    fn la_hora_nunca_se_repite_ni_va_hacia_atras() {
        let mut horas = Horas::default();
        assert_eq!(horas.marcar(100, 0), 100);
        assert_eq!(horas.marcar(116, 0), 116);
        // Pausa de 500 ms, y el primero de despues salio en pantalla justo antes de reanudar.
        assert_eq!(horas.marcar(610, 500), 117);
        assert_eq!(horas.marcar(650, 500), 150);
    }
}
