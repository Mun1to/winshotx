/**
 * Dibuja el escritorio en pixel art del pie y lo guarda en img/pie-noche.png y img/pie-dia.png.
 *
 *   node frontlaxweb/hacer-pie.mjs
 *
 * Todo lo que hay encima de la mesa es algo que hace winshotx: el monitor grande recorta una zona, el
 * portátil graba, el vertical captura una página larga bajando sola y el ancho es el editor. Los tres
 * disquetes son los de la nota de la portada y la taza es la del café. Se dibuja con código, sin
 * programas ni librerías: así un cambio es una línea y no un archivo que nadie sabe abrir.
 *
 * Cada pieza es una fila de la hoja, con sus fotogramas uno al lado del otro. Las medidas (ancho, alto,
 * fila y fotogramas) las lee el CSS de las variables de `.mesa`: las imprime este guion al acabar.
 */
import { writeFile } from "node:fs/promises";
import { deflateSync, crc32 } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const aqui = dirname(fileURLToPath(import.meta.url));

/* ------------------------------------------------------------------ el lienzo */
class Lienzo {
  constructor(w, h) { this.w = w; this.h = h; this.d = Buffer.alloc(w * h * 4); }
  p(x, y, c) {
    if (!c || x < 0 || y < 0 || x >= this.w || y >= this.h) return;
    const i = (y * this.w + x) * 4;
    this.d[i] = parseInt(c.slice(1, 3), 16); this.d[i + 1] = parseInt(c.slice(3, 5), 16);
    this.d[i + 2] = parseInt(c.slice(5, 7), 16); this.d[i + 3] = 255;
  }
  r(x, y, w, h, c) { for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) this.p(x + i, y + j, c); }
  /** Un marco de un píxel, con las esquinas quitadas. */
  caja(x, y, w, h, borde, relleno) {
    if (relleno) this.r(x + 1, y + 1, w - 2, h - 2, relleno);
    this.r(x + 1, y, w - 2, 1, borde); this.r(x + 1, y + h - 1, w - 2, 1, borde);
    this.r(x, y + 1, 1, h - 2, borde); this.r(x + w - 1, y + 1, 1, h - 2, borde);
  }
  /** Las cuatro esquinas de una selección, que son también las de la marca. */
  esquinas(x, y, w, h, c, l = 5) {
    for (const [a, b, sx, sy] of [[x, y, 1, 1], [x + w - 1, y, -1, 1], [x, y + h - 1, 1, -1], [x + w - 1, y + h - 1, -1, -1]])
      for (let k = 0; k < l; k++) { this.p(a + sx * k, b, c); this.p(a + sx * k, b + sy, c); this.p(a, b + sy * k, c); this.p(a + sx, b + sy * k, c); }
  }
  dibujo(x, y, filas, colores) { filas.forEach((f, j) => [...f].forEach((q, i) => this.p(x + i, y + j, colores[q]))); }
  pega(otro, x, y) {
    for (let j = 0; j < otro.h; j++) for (let i = 0; i < otro.w; i++) {
      const a = (j * otro.w + i) * 4;
      if (otro.d[a + 3]) otro.d.copy(this.d, ((y + j) * this.w + x + i) * 4, a, a + 4);
    }
  }
}

/** PNG con paleta: el dibujo tiene menos de 256 colores y así pesa unos pocos KB. */
function png(l) {
  const paleta = new Map([["0,0,0,0", 0]]);
  const filas = Buffer.alloc((l.w + 1) * l.h);
  for (let y = 0; y < l.h; y++) for (let x = 0; x < l.w; x++) {
    const i = (y * l.w + x) * 4;
    const c = l.d[i + 3] ? `${l.d[i]},${l.d[i + 1]},${l.d[i + 2]},255` : "0,0,0,0";
    if (!paleta.has(c)) paleta.set(c, paleta.size);
    filas[y * (l.w + 1) + 1 + x] = paleta.get(c);
  }
  if (paleta.size > 256) throw new Error(`${paleta.size} colores: no cabe en una paleta`);
  const trozo = (tipo, datos) => {
    const cuerpo = Buffer.concat([Buffer.from(tipo), datos]);
    const fin = Buffer.alloc(4); fin.writeUInt32BE(crc32(cuerpo));
    const largo = Buffer.alloc(4); largo.writeUInt32BE(datos.length);
    return Buffer.concat([largo, cuerpo, fin]);
  };
  const cab = Buffer.alloc(13); cab.writeUInt32BE(l.w, 0); cab.writeUInt32BE(l.h, 4); cab.set([8, 3, 0, 0, 0], 8);
  const cs = [...paleta.keys()].map((c) => c.split(",").map(Number));
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), trozo("IHDR", cab),
    trozo("PLTE", Buffer.from(cs.flatMap((c) => c.slice(0, 3)))), trozo("tRNS", Buffer.from(cs.map((c) => c[3]))),
    trozo("IDAT", deflateSync(filas, { level: 9 })), trozo("IEND", Buffer.alloc(0)),
  ]);
}

/* ------------------------------------------------------------------ los colores */
const COMUN = {
  azul: "#0a9bff", azulO: "#0077cc", azulC: "#4fb8ff", cielo: "#bfe4ff", blanco: "#f6fbff", rojo: "#ff4d5e", ambar: "#ffc857", ambarO: "#e09a2b",
  tinta: "#0b1626", noche: "#0f2036", panel: "#16293f", panel2: "#203853", gris: "#5f7c9c", verde: "#2fae84", verdeO: "#1d7f62", barro: "#c4704a", barroO: "#96502f",
};
const TEMAS = {
  noche: { ...COMUN, borde: "#050d18", caja: "#2c435f", cajaC: "#46617f", cajaO: "#1c2e45", pie: "#253a54" },
  dia: { ...COMUN, borde: "#14304d", caja: "#dbe7f2", cajaC: "#f6fafd", cajaO: "#a9c0d6", pie: "#bccfe1" },
};

/* ------------------------------------------------------------------ las piezas */
/** Un monitor con su peana, vacío: devuelve dónde empieza la pantalla. */
function monitor(l, c, w, h, peana = 12) {
  l.caja(0, 0, w, h - peana, c.borde, c.caja);
  l.r(1, 1, w - 2, 1, c.cajaC);
  l.caja(3, 3, w - 6, h - peana - 9, c.borde, c.noche);
  l.p(w - 6, h - peana - 4, c.azulC); l.p(w - 7, h - peana - 4, c.azulC);
  const m = w >> 1;
  l.r(m - 6, h - peana, 12, peana - 3, c.borde); l.r(m - 5, h - peana, 10, peana - 3, c.pie); l.r(m - 5, h - peana, 10, 2, c.cajaO);
  l.caja(m - 17, h - 4, 34, 4, c.borde, c.caja); l.r(m - 16, h - 3, 32, 1, c.cajaC);
  return { x: 4, y: 4, w: w - 8, h: h - peana - 11 };
}

/** Un paisaje de fondo de pantalla: cielo por franjas, una luna y dos filas de colinas. */
function paisaje(l, z, c, apagado) {
  const franjas = apagado ? ["#0b2038", "#0d2744", "#0f2e51", "#11365e"] : ["#0077cc", "#0a8bea", "#2aa6fb", "#7cc8fb"];
  const luna = apagado ? "#5d7690" : c.blanco;
  const [lejos, cerca] = apagado ? ["#0c2b49", "#0a2039"] : ["#0a62ac", "#084678"];
  for (let y = 0; y < z.h; y++) {
    const f = Math.min(3, Math.floor((y / z.h) * 4.6));
    for (let x = 0; x < z.w; x++) {
      // Entre franja y franja, una trama: es como se hacía un degradado con pocos colores.
      const resto = (y / z.h) * 4.6 - f;
      const trama = f < 3 && resto > 0.7 && (x + y) % 2 === 0;
      l.p(z.x + x, z.y + y, franjas[trama ? f + 1 : f]);
    }
  }
  const [lx, ly] = [Math.round(z.w * 0.66), Math.round(z.h * 0.3)];
  for (let y = -5; y <= 5; y++) for (let x = -5; x <= 5; x++) if (x * x + y * y <= 27) l.p(z.x + lx + x, z.y + ly + y, luna);
  for (let x = 0; x < z.w; x++) {
    const a = Math.round(z.h * 0.62 - Math.sin(x / 9 + 0.6) * 5 - Math.sin(x / 23) * 3);
    const b = Math.round(z.h * 0.8 - Math.sin(x / 14 + 3.4) * 5);
    for (let y = a; y < z.h; y++) l.p(z.x + x, z.y + y, y >= b ? cerca : lejos);
  }
}

const PIEZAS = {
  lampara: { w: 38, h: 62, f: 1, pinta(l, c) {
    // La tulipa, el brazo en dos tramos y la base.
    l.dibujo(0, 2, [".............oooo.", "...........ooAAAAo", ".........ooAAAAAAo", ".......ooABAAAAAAo", ".....ooABBAAAAAAo.", "...ooABBAAAAAAAAo.", "..oABBAAAAAAAAAo..", ".oAAAAAAAAAAAAo...", ".ooooooooooooo....", "..yyyyyyyyyyy.....", "...yyyyyyyyy......"], { o: c.borde, A: c.azul, B: c.azulC, y: c.ambar });
    for (let k = 0; k < 14; k++) { l.r(17 + k, 8 + k, 3, 2, c.borde); l.p(18 + k, 8 + k, c.cajaC); }
    l.caja(28, 20, 7, 7, c.borde, c.azulO); l.r(30, 22, 3, 3, c.azulC);
    for (let k = 0; k < 31; k++) { const x = 31 - Math.round(k / 3.2); l.r(x - 1, 27 + k, 4, 1, c.borde); l.r(x, 27 + k, 2, 1, c.caja); }
    l.caja(8, 57, 28, 5, c.borde, c.azulO); l.r(9, 58, 26, 1, c.azulC);
  } },
  captura: { w: 92, h: 74, f: 6, pinta(l, c, n) {
    const z = monitor(l, c, 92, 74);
    paisaje(l, z, c, true);
    // La selección crece desde arriba a la izquierda, se queda y vuelve a empezar.
    const [sw, sh] = [[0, 0], [16, 11], [32, 21], [46, 30], [46, 30], [46, 30]][n];
    const [x, y] = [18, 9];
    if (sw) {
      const vivo = new Lienzo(l.w, l.h); paisaje(vivo, z, c, false);
      for (let j = 0; j < sh; j++) for (let i = 0; i < sw; i++) {
        const a = ((z.y + y + j) * l.w + z.x + x + i) * 4; vivo.d.copy(l.d, a, a, a + 4);
      }
      l.esquinas(z.x + x - 1, z.y + y - 1, sw + 2, sh + 2, c.blanco, Math.min(6, sh >> 1));
    }
    const [px, py] = [z.x + x + Math.max(sw, 1), z.y + y + Math.max(sh, 1)];
    l.dibujo(px, py, ["o......", "oo.....", "owo....", "owwo...", "owwwo..", "owwwwo.", "owwooo.", "owo....", "oo....."], { o: c.tinta, w: c.blanco });
  } },
  disquetes: { w: 44, h: 32, f: 1, pinta(l, c) {
    // Dos tumbados y uno de pie, apoyado encima.
    const tumbado = (x, y, col, claro) => { l.caja(x, y, 40, 6, c.borde, col); l.r(x + 1, y + 1, 38, 1, claro); l.r(x + 5, y + 2, 12, 3, c.blanco); l.r(x + 26, y + 2, 9, 3, c.cajaO); };
    tumbado(3, 26, c.cajaO, c.caja); tumbado(1, 21, c.azulO, c.azul);
    l.caja(10, 0, 22, 22, c.borde, c.azul); l.r(11, 1, 20, 1, c.azulC);
    l.r(15, 1, 12, 7, c.borde); l.r(15, 1, 11, 6, c.cielo); l.r(22, 2, 3, 4, c.azulO);
    l.r(13, 11, 16, 10, c.blanco); l.r(15, 13, 12, 1, c.gris); l.r(15, 16, 9, 1, c.gris); l.p(30, 20, c.borde);
  } },
  portatil: { w: 96, h: 58, f: 4, pinta(l, c, n) {
    l.caja(10, 0, 76, 50, c.borde, c.caja); l.r(11, 1, 74, 1, c.cajaC);
    const z = { x: 13, y: 3, w: 70, h: 43 };
    l.caja(z.x, z.y, z.w, z.h, c.borde, c.noche);
    // Una ventana con un vídeo que se está grabando, el marco rojo alrededor y la onda del sonido debajo.
    l.r(z.x + 10, z.y + 6, 50, 26, c.panel2); l.r(z.x + 10, z.y + 6, 50, 4, c.gris);
    l.p(z.x + 12, z.y + 7, c.cielo); l.p(z.x + 14, z.y + 7, c.cielo); l.p(z.x + 16, z.y + 7, c.cielo);
    l.r(z.x + 12, z.y + 12, 46, 18, c.azulO);
    const s = [0, 3, 6, 3][n];
    l.r(z.x + 16 + s, z.y + 21, 8, 8, c.cielo); l.r(z.x + 30, z.y + 18 - (s >> 1), 6, 11 + (s >> 1), c.azulC); l.r(z.x + 42 - s, z.y + 23, 12, 6, c.blanco);
    l.esquinas(z.x + 7, z.y + 3, 56, 32, c.rojo, 7);
    l.r(z.x + 18, z.y + 36, 34, 5, c.panel); l.r(z.x + 20, z.y + 37, 3, 3, n % 2 ? c.panel2 : c.rojo);
    for (let k = 0; k < 12; k++) { const a = 1 + ((k * 7 + n * 5) % 4); l.r(z.x + 26 + k * 2, z.y + 39 - (a >> 1), 1, a, c.cielo); }
    l.caja(0, 50, 96, 8, c.borde, c.cajaC); l.r(1, 54, 94, 3, c.cajaO); l.r(38, 51, 20, 2, c.cajaO);
  } },
  taza: { w: 30, h: 40, f: 4, pinta(l, c, n) {
    l.caja(1, 17, 21, 23, c.borde, c.blanco); l.r(2, 18, 2, 21, c.cielo); l.r(2, 18, 19, 2, "#6b3d24");
    l.r(22, 22, 5, 2, c.borde); l.r(26, 23, 2, 9, c.borde); l.r(22, 31, 5, 2, c.borde); l.r(22, 24, 4, 1, c.blanco); l.r(25, 24, 1, 7, c.blanco); l.r(22, 30, 4, 1, c.blanco);
    // La marca, en la taza.
    l.esquinas(6, 23, 12, 12, c.azul, 3); for (let k = 0; k < 4; k++) { l.r(10 + k, 27 + k, 1, 1, c.tinta); l.r(13 - k, 27 + k, 1, 1, c.tinta); }
    // El humo: dos hilos que suben haciendo ondas.
    for (const [x, fase] of [[8, 0], [14, 2]]) for (let y = 0; y < 12; y++) {
      const q = (y + n * 2 + fase * 3) % 8; if ((y + n * 3 + fase) % 12 > 8) continue;
      l.p(x + (q < 4 ? 0 : 1), 14 - y, y > 8 ? c.gris : c.cajaC);
    }
  } },
  vertical: { w: 52, h: 88, f: 6, pinta(l, c, n) {
    const z = monitor(l, c, 52, 88, 10);
    // Una página larga que baja sola por detrás de la selección, y a su derecha lo que ya se ha cosido.
    l.r(z.x, z.y, z.w, z.h, c.blanco);
    const fila = (y) => {
      const t = ((y % 36) + 36) % 36;
      if (t < 2) return [[3, 22, c.tinta]];
      if (t === 5 || t === 8 || t === 11) return [[3, t === 11 ? 18 : 30, c.gris]];
      if (t >= 15 && t < 27) return [[3, 34, t < 21 ? c.azulC : c.azul]];
      if (t === 30 || t === 33) return [[3, t === 33 ? 24 : 32, c.gris]];
      return [];
    };
    for (let y = 0; y < z.h; y++) for (const [x, w, col] of fila(y + n * 6)) l.r(z.x + x, z.y + y, Math.min(w, z.w - x - 3), 1, col);
    l.esquinas(z.x + 1, z.y + 12, z.w - 2, 38, c.azulO, 6);
    l.dibujo(z.x + 33, z.y + 38, ["ooooooo", "obbbbbo", "obwbwbo", "obbwbbo", "obbbbbo", "ooooooo"], { o: c.azulO, b: c.azul, w: c.blanco });
  } },
  editor: { w: 104, h: 68, f: 4, pinta(l, c, n) {
    const z = monitor(l, c, 104, 68);
    l.r(z.x, z.y, z.w, z.h, c.noche); l.r(z.x, z.y, z.w, 4, c.panel2);
    // El lienzo con un fondo del Estudio, la captura con su sombra y una flecha que la señala.
    for (let y = 0; y < 27; y++) for (let x = 0; x < 68; x++) l.p(z.x + 3 + x, z.y + 7 + y, (x + y * 2) / 122 + (((x + y) % 2) * 0.06) > 0.55 ? c.azulO : c.azul);
    l.r(z.x + 17, z.y + 13, 42, 18, "#04508c"); l.caja(z.x + 15, z.y + 11, 42, 18, c.blanco, c.blanco);
    l.r(z.x + 18, z.y + 14, 16, 2, c.tinta); l.r(z.x + 18, z.y + 18, 24, 1, c.gris); l.r(z.x + 18, z.y + 21, 20, 1, c.gris); l.r(z.x + 18, z.y + 24, 10, 3, c.azul);
    for (let k = 0; k < 9; k++) l.r(z.x + 52 - k, z.y + 16 + k, 2, 2, c.rojo);
    l.r(z.x + 43, z.y + 20, 2, 7, c.rojo); l.r(z.x + 43, z.y + 25, 7, 2, c.rojo);
    // El panel de la derecha: las muestras de fondo.
    ["#0a9bff", "#ffc857", "#2fae84", "#bfe4ff", "#ff4d5e", "#5f7c9c"].forEach((q, i) => l.r(z.x + 75 + (i % 3) * 6, z.y + 9 + Math.floor(i / 3) * 6, 4, 4, q));
    l.r(z.x + 75, z.y + 23, 16, 1, c.gris); l.r(z.x + 75 + 6, z.y + 22, 2, 3, c.blanco); l.r(z.x + 75, z.y + 29, 16, 1, c.gris); l.r(z.x + 75 + 11, z.y + 28, 2, 3, c.blanco);
    // La línea de tiempo, con sus trozos y el cabezal que avanza.
    l.r(z.x + 3, z.y + 37, 90, 6, c.panel); l.r(z.x + 4, z.y + 38, 30, 4, c.azulO); l.r(z.x + 36, z.y + 38, 22, 4, c.azulO); l.r(z.x + 60, z.y + 38, 32, 4, c.azulO);
    l.r(z.x + 12, z.y + 38, 10, 4, c.ambar); l.r(z.x + 66, z.y + 38, 12, 4, c.ambar);
    l.r(z.x + 20 + n * 8, z.y + 35, 1, 9, c.blanco); l.r(z.x + 19 + n * 8, z.y + 35, 3, 2, c.blanco);
  } },
  planta: { w: 30, h: 46, f: 1, pinta(l, c) {
    const hoja = (x, y, dx, largo) => { for (let k = 0; k < largo; k++) { const g = k < 3 || k > largo - 4 ? 1 : 2; for (let q = 0; q < g + 1; q++) l.p(Math.round(x + dx * k) + q, y - k, q === 0 ? c.verdeO : c.verde); } };
    hoja(14, 30, 0, 27); hoja(13, 30, -0.45, 23); hoja(15, 30, 0.45, 22); hoja(12, 30, -0.9, 13); hoja(16, 30, 0.85, 14);
    l.caja(5, 29, 20, 5, c.borde, c.barro); l.r(6, 30, 18, 1, "#dd8a62");
    for (let y = 0; y < 12; y++) { const m = Math.floor(y / 5); l.r(6 + m, 33 + y, 18 - m * 2, 1, c.borde); l.r(7 + m, 33 + y, 16 - m * 2, 1, y > 8 ? c.barroO : c.barro); }
    l.r(9, 45, 12, 1, c.borde);
  } },
};

/* ------------------------------------------------------------------ la hoja */
const ancho = Math.max(...Object.values(PIEZAS).map((p) => p.w * p.f));
const alto = Object.values(PIEZAS).reduce((t, p) => t + p.h, 0);
for (const [tema, colores] of Object.entries(TEMAS)) {
  const hoja = new Lienzo(ancho, alto);
  let y = 0;
  for (const p of Object.values(PIEZAS)) {
    for (let n = 0; n < p.f; n++) { const l = new Lienzo(p.w, p.h); p.pinta(l, colores, n); hoja.pega(l, n * p.w, y); }
    p.y = y; y += p.h;
  }
  const datos = png(hoja);
  await writeFile(join(aqui, "img", `pie-${tema}.png`), datos);
  console.log(`img/pie-${tema}.png  ${ancho} x ${alto}  ${(datos.length / 1024).toFixed(1)} KB`);
}
console.log(`.mesa { --hoja-w: ${ancho}; --hoja-h: ${alto}; }`);
for (const [n, p] of Object.entries(PIEZAS)) console.log(`.mesa .${n} { --w: ${p.w}; --h: ${p.h}; --y: ${p.y}; --f: ${p.f}; }`);
