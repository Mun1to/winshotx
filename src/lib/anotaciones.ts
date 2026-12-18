/**
 * Las marcas que se pueden dibujar sobre una captura antes de exportarla.
 *
 * Las seis de siempre (flecha, rectángulo, texto, resaltado, paso y mosaico) y las cinco
 * que entraron el 11 de noviembre de 2026 con el plan de CleanShot X: elipse, línea, lápiz,
 * foco y flecha curva. **Y aquí se para**: el editor de imagen no es el producto. Lo que
 * hace falta para señalar algo, para tapar un dato o para explicar un orden está aquí; lo
 * demás es otro programa.
 *
 * Quien pinta de verdad es Rust (`src-tauri/src/encode/anotacion.rs`). Lo que hay aquí es
 * la geometría que comparten los dos lados: la vista previa la dibuja en SVG con estas
 * mismas cuentas, y las pruebas de los dos lados leen las mismas marcas de
 * `marcas-de-prueba.json`.
 */
export type Herramienta =
  | "arrow"
  | "curve"
  | "line"
  | "box"
  | "ellipse"
  | "pen"
  | "text"
  | "highlight"
  | "step"
  | "focus"
  | "blur";

/** Un punto de 0 a 1 sobre el ancho y el alto de la imagen. */
export type Punto = [number, number];

/**
 * Una marca, con sus dos esquinas **de 0 a 1** sobre el ancho y el alto de la imagen.
 *
 * En tanto por uno y no en píxeles porque quien dibuja lo hace sobre una vista previa que
 * casi nunca mide lo que va a medir el archivo. Así el mismo dibujo vale exportando al
 * 50 % o al doble, sin recalcular nada.
 */
export interface Anotacion {
  kind: Herramienta;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  /** En `#rrggbb`. El mosaico y el foco lo ignoran. */
  color: string;
  /** Lo que dice, si es un texto. Y en un paso, su número. */
  text: string;
  /**
   * Los puntos de más de dos marcas. En el lápiz, el trazo entero; en la flecha curva,
   * uno solo: el punto de control, de donde «tira» la curva. Las demás no lo llevan.
   */
  puntos?: Punto[];
  /**
   * El tamaño de un texto o de un paso contra el de siempre: 2 es el doble (issues 18 y 19).
   * Sin él, 1, y así se leen las marcas de antes. Multiplica el tamaño que sale del ancho de
   * la imagen en vez de sustituirlo, así que sigue creciendo con ella: un texto al doble sigue
   * al doble exportando al 50 %. Las demás marcas no lo llevan.
   */
  escala?: number;
}

/** Hasta dónde se puede encoger y agrandar un texto o un paso. Rust lee los mismos topes. */
export const ESCALA_MINIMA = 0.5;
export const ESCALA_MAXIMA = 4;

/** Los tamaños por los que van pasando los botones de la barra, de menos a más. */
export const TAMANOS = [0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4];

/** Las marcas que llevan tamaño: las que se ponen con un clic y llevan letra. */
export function seEscala(marca: Anotacion | undefined): boolean {
  return marca?.kind === "text" || marca?.kind === "step";
}

/** El tamaño de una marca, de 1 si no lleva ninguno y dentro de sus topes si lleva uno raro. */
export function escalaDe(marca: Anotacion): number {
  const e = marca.escala;
  if (e === undefined || !Number.isFinite(e) || e <= 0) return 1;
  return Math.min(ESCALA_MAXIMA, Math.max(ESCALA_MINIMA, e));
}

/**
 * La marca con ese tamaño. Con el de siempre no se guarda nada: una marca devuelta a su
 * tamaño es igual que una que nunca se tocó, y deshacer o comparar no ve diferencia.
 */
export function conEscala(marca: Anotacion, escala: number): Anotacion {
  const { escala: _antes, ...resto } = marca;
  return escala === 1 ? resto : { ...resto, escala };
}

/**
 * El tamaño siguiente de la lista hacia arriba o hacia abajo. Desde uno que no está en ella
 * (el que deja el asa al estirar), el primero que ya es más grande o más pequeño.
 */
export function tamanoSiguiente(actual: number, sentido: 1 | -1): number {
  const casi = 0.001;
  if (sentido === 1) return TAMANOS.find((t) => t > actual + casi) ?? TAMANOS[TAMANOS.length - 1];
  return [...TAMANOS].reverse().find((t) => t < actual - casi) ?? TAMANOS[0];
}

/** Los colores de las marcas que están a la vista. Cinco, y el primero es el de señalar. */
export const COLORES = ["#ef4444", "#0a9bff", "#22c55e", "#fbbf24", "#111827"];

/**
 * Otros cinco, detrás de «Más colores» (issue #23): naranja, morado, rosa, gris y blanco, que
 * es el que faltaba para señalar sobre una captura oscura. Y debajo, la paleta con cualquiera.
 */
export const MAS_COLORES = ["#f97316", "#8b5cf6", "#ec4899", "#9ca3af", "#ffffff"];

/**
 * Con qué se escribe encima de un color de marca: en blanco, o en oscuro si el color es tan
 * claro que el blanco no se leería (el número de un paso blanco no se veía). La misma cuenta
 * está en Rust (`encode::anotacion::encima_de`), y las dos pruebas leen los mismos casos de
 * `marcas-de-prueba.json`.
 */
export function encimaDe(color: string): string {
  const n = Number.parseInt(color.replace("#", ""), 16);
  if (!Number.isFinite(n)) return "#ffffff";
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  return r * 299 + g * 587 + b * 114 > 205_000 ? "#111827" : "#ffffff";
}

/** El color con el que sale el resaltado, que no se elige: un marcador es amarillo. */
export const COLOR_RESALTADO = "#fbbf24";

/**
 * Cuánto oscurece el foco lo que queda fuera de su zona. Es `FOCO_OSCURECE` de Rust, y
 * `marcas-de-prueba.json` lo lleva escrito para que las dos pruebas se pongan rojas si
 * alguien cambia uno sin el otro.
 */
export const FOCO_OSCURECE = 0.55;

/**
 * Un punto de la flecha curva, con `t` de 0 (el origen) a 1 (la punta).
 *
 * Bézier cuadrática, igual que `encode::anotacion::punto_de_curva` y que la `Q` del SVG:
 * sale de `p0`, llega a `p2`, y `c` tira de ella sin que la curva llegue a tocarlo.
 */
export function puntoDeCurva(p0: Punto, c: Punto, p2: Punto, t: number): Punto {
  const u = 1 - t;
  return [
    u * u * p0[0] + 2 * u * t * c[0] + t * t * p2[0],
    u * u * p0[1] + 2 * u * t * c[1] + t * t * p2[1],
  ];
}

/**
 * El punto de control de una flecha curva, sacado del camino que hizo el ratón.
 *
 * Nadie quiere colocar un punto de control a mano: se dibuja la curva y ya. Se busca el
 * punto del camino que queda a mitad de recorrido, y se pone el control donde hace falta
 * para que la curva pase JUSTO por ahí a la mitad (con t = 0,5 la cuadrática pasa por el
 * punto medio entre el control y la media de los extremos, así que se despeja).
 *
 * Si el camino es casi recto, el control cae en medio y la flecha sale recta: un pulso
 * que tiembla no debería doblar nada.
 */
export function controlDeCurva(camino: Punto[]): Punto {
  const p0 = camino[0];
  const p2 = camino[camino.length - 1];
  const recto: Punto = [(p0[0] + p2[0]) / 2, (p0[1] + p2[1]) / 2];
  if (camino.length < 3) return recto;
  // El recorrido acumulado, para dar con el punto que queda a la mitad.
  const tramos = camino.slice(1).map((p, i) => Math.hypot(p[0] - camino[i][0], p[1] - camino[i][1]));
  const total = tramos.reduce((a, b) => a + b, 0);
  if (total === 0) return recto;
  let andado = 0;
  let medio: Punto = recto;
  for (let i = 0; i < tramos.length; i++) {
    if (andado + tramos[i] >= total / 2) {
      const f = tramos[i] === 0 ? 0 : (total / 2 - andado) / tramos[i];
      medio = [
        camino[i][0] + (camino[i + 1][0] - camino[i][0]) * f,
        camino[i][1] + (camino[i + 1][1] - camino[i][1]) * f,
      ];
      break;
    }
    andado += tramos[i];
  }
  // Cuánto se separa la mitad del camino de la recta, contra lo largo que es la flecha.
  const cuerda = Math.hypot(p2[0] - p0[0], p2[1] - p0[1]);
  const separacion = Math.hypot(medio[0] - recto[0], medio[1] - recto[1]);
  if (cuerda === 0 || separacion / cuerda < 0.04) return recto;
  return [2 * medio[0] - recto[0], 2 * medio[1] - recto[1]];
}

/**
 * La marca movida `dx` y `dy` (de 0 a 1), sin que se salga de la imagen.
 *
 * Se mueve entera: las dos esquinas, el trazo del lápiz y el punto de control de la curva,
 * que si se quedara quieto doblaría la flecha hacia otro lado. Contra el borde se para la
 * marca entera, no solo la esquina que toca: estirarla o aplastarla sería otra marca, y una
 * que se sale por fuera es una que no se puede volver a coger. El punto de control no
 * cuenta para el borde: puede caer fuera aunque la curva quepa.
 */
export function desplazar(marca: Anotacion, dx: number, dy: number): Anotacion {
  const delTrazo = marca.kind === "pen" ? (marca.puntos ?? []) : [];
  const xs = [marca.x1, marca.x2, ...delTrazo.map((p) => p[0])];
  const ys = [marca.y1, marca.y2, ...delTrazo.map((p) => p[1])];
  const tope = (d: number, vs: number[]) => Math.min(1 - Math.max(...vs), Math.max(-Math.min(...vs), d));
  const [mx, my] = [tope(dx, xs), tope(dy, ys)];
  const dentro = (v: number) => Math.min(1, Math.max(0, v));
  const movida: Anotacion = {
    ...marca,
    x1: dentro(marca.x1 + mx),
    y1: dentro(marca.y1 + my),
    x2: dentro(marca.x2 + mx),
    y2: dentro(marca.y2 + my),
  };
  if (marca.puntos) {
    movida.puntos = marca.puntos.map(([x, y]) =>
      marca.kind === "pen" ? [dentro(x + mx), dentro(y + my)] : [x + mx, y + my],
    );
  }
  return movida;
}

/**
 * Los pasos numerados otra vez del 1 en adelante, en el orden en que se pusieron.
 *
 * Hace falta al quitar uno de en medio: de 1, 2 y 3 sin el 2 quedaría 1 y 3, y el siguiente
 * que se pusiera sería otro 3. Lo demás se queda como estaba, y si ya iban seguidos, la
 * lista sale igual.
 */
export function renumerarPasos(marcas: Anotacion[]): Anotacion[] {
  let n = 0;
  return marcas.map((a) => {
    if (a.kind !== "step") return a;
    n += 1;
    return a.text === String(n) ? a : { ...a, text: String(n) };
  });
}

/**
 * Aclara un trazo a mano: quita los puntos que no cambian el dibujo.
 *
 * El ratón manda un punto cada pocos milisegundos, y un garabato de dos segundos son
 * cientos de puntos casi en línea. Se quedan los que doblan el trazo más de `tolerancia`
 * (Ramer-Douglas-Peucker), que con 0,001 es una fracción de píxel en la vista previa: el
 * dibujo sale igual y la petición de exportar pesa una décima parte.
 */
export function simplificarTrazo(puntos: Punto[], tolerancia = 0.001): Punto[] {
  if (puntos.length < 3) return puntos;
  const dentro = (desde: number, hasta: number, quedan: boolean[]) => {
    const [a, b] = [puntos[desde], puntos[hasta]];
    const largo = Math.hypot(b[0] - a[0], b[1] - a[1]);
    let peor = -1;
    let lejos = 0;
    for (let i = desde + 1; i < hasta; i++) {
      const p = puntos[i];
      const d =
        largo === 0
          ? Math.hypot(p[0] - a[0], p[1] - a[1])
          : Math.abs((b[0] - a[0]) * (a[1] - p[1]) - (a[0] - p[0]) * (b[1] - a[1])) / largo;
      if (d > lejos) {
        lejos = d;
        peor = i;
      }
    }
    if (peor !== -1 && lejos > tolerancia) {
      quedan[peor] = true;
      dentro(desde, peor, quedan);
      dentro(peor, hasta, quedan);
    }
  };
  const quedan = puntos.map((_, i) => i === 0 || i === puntos.length - 1);
  dentro(0, puntos.length - 1, quedan);
  return puntos.filter((_, i) => quedan[i]);
}
