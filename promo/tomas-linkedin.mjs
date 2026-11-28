/**
 * Los planos cuadrados de winshotx para el vídeo de LinkedIn «Lo que ya está publicado» (28-nov-2026): la app de
 * verdad (el bundle de `dist/` servido por el banco de fotos, como en `capturas.mjs`) movida con un ratón de
 * Playwright, y una cámara que se acerca a lo que pasa. No abre nada en el escritorio de nadie.
 *
 *   (en la raíz)   pnpm build
 *   (aquí)         node tomas-linkedin.mjs                     los cuatro planos
 *                  node tomas-linkedin.mjs 1 3                 solo esos
 *                  node tomas-linkedin.mjs --salida=<carpeta>  dónde dejar los MP4 (si no, la de MarcaPersonal)
 *                  node tomas-linkedin.mjs --sin-fuentes       vuelve a componer con las fotos de la última vez
 *
 * Cada plano se hace en dos pasos:
 *  1. Fuentes: una foto de la ventana entera por fotograma (a 2 píxeles por píxel de CSS, para poder acercarse
 *     sin emborronar), con dónde estaba el ratón. El reloj de la página es de mentira (`page.clock`) y corre un
 *     fotograma entre foto y foto, así que lo que se anima sale a su velocidad.
 *  2. Cámara: cada fotograma se recorta a un cuadrado que se mueve entre puntos clave con una curva que arranca y
 *     frena suave, se pinta el puntero (una foto sin ventana no lo lleva) y sale a 1080 x 1080, 30 fps, H.264.
 *
 * Fuera de git: las fotos van a `%TEMP%\winshotx-tomas-linkedin\`.
 */
import { chromium } from "playwright";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { readFile, writeFile, mkdir, rm } from "node:fs/promises";
import { existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const aqui = dirname(fileURLToPath(import.meta.url));
const raiz = resolve(aqui, "..");
const banco = join(raiz, "scripts", "ver-ventana.mjs");
const TRABAJO = join(tmpdir(), "winshotx-tomas-linkedin");
const args = process.argv.slice(2);
const SALIDA = resolve(
  args.find((a) => a.startsWith("--salida="))?.slice("--salida=".length) ??
    "C:\\proyectos\\MarcaPersonal\\redes\\edicion\\trabajo\\publicado\\tomas\\winshotx",
);
const sinFuentes = args.includes("--sin-fuentes");
const pedidos = args.filter((a) => !a.startsWith("--")).map(Number);
const quiero = (n) => pedidos.length === 0 || pedidos.includes(n);

const FPS = 30;
const ESCALA = 2;
const LADO = 1080;

if (!existsSync(join(raiz, "dist", "index.html"))) {
  console.error("no hay dist/: corre antes `pnpm build` en la raíz");
  process.exit(1);
}

/* ------------------------------------------------------------------ utilidades */

/** Una curva de 0 a 1 que arranca y frena suave. */
const suave = (t) => (t <= 0 ? 0 : t >= 1 ? 1 : t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
const mezcla = (a, b, t) => a + (b - a) * t;

function ffmpeg(lista) {
  return new Promise((ok, mal) => {
    const hijo = spawn("ffmpeg", ["-hide_banner", "-loglevel", "error", "-y", ...lista], { stdio: ["ignore", "ignore", "pipe"] });
    let error = "";
    hijo.stderr.on("data", (d) => (error += d));
    hijo.on("error", () => mal(new Error("no encuentro ffmpeg")));
    hijo.on("exit", (c) => (c === 0 ? ok() : mal(new Error(`ffmpeg salió con ${c}:\n${error}`))));
  });
}

/** Levanta el banco con --servir y devuelve la URL y cómo apagarlo. */
function servirBanco(lista) {
  return new Promise((ok, mal) => {
    const hijo = spawn(process.execPath, [banco, ...lista, "--servir"], { cwd: raiz, stdio: ["ignore", "pipe", "pipe"] });
    let texto = "";
    hijo.stdout.on("data", (d) => {
      texto += d;
      const url = texto.match(/http:\/\/127\.0\.0\.1:\d+\/\S+/);
      if (url) ok({ url: url[0], apagar: () => hijo.kill() });
    });
    hijo.stderr.on("data", (d) => (texto += d));
    hijo.on("exit", (c) => mal(new Error(`ver-ventana --servir salió con ${c}:\n${texto}`)));
  });
}

/** Va apuntando los fotogramas de un plano: la foto y dónde estaba el puntero, con qué forma. */
class Rodaje {
  constructor(dir) {
    this.dir = dir;
    this.fotogramas = [];
  }
  async foto(pagina, raton, forma) {
    const img = `${String(this.fotogramas.length).padStart(4, "0")}.jpg`;
    await pagina.screenshot({ path: join(this.dir, img), type: "jpeg", quality: 94 });
    this.fotogramas.push({ img, raton, forma });
  }
  /** Repite la última foto (para lo que se queda quieto sin gastar otra). */
  repite(raton, forma) {
    const ultimo = this.fotogramas.at(-1);
    this.fotogramas.push({ img: ultimo.img, raton: raton ?? ultimo.raton, forma: forma ?? ultimo.forma });
  }
  async guardar(extra) {
    await writeFile(join(this.dir, "plano.json"), JSON.stringify({ escala: ESCALA, fotogramas: this.fotogramas, ...extra }, null, 1));
    console.log(`  ${this.fotogramas.length} fotogramas (${(this.fotogramas.length / FPS).toFixed(2)} s)`);
  }
}

async function carpetaLimpia(nombre) {
  const dir = join(TRABAJO, nombre);
  await rm(dir, { recursive: true, force: true });
  await mkdir(dir, { recursive: true });
  return dir;
}

/** Mueve el ratón de verdad por un tramo, una foto por fotograma. */
async function tramo(pagina, rodaje, { de, a, s, forma, reloj = true, espera = 0 }) {
  const cuantos = Math.max(1, Math.round(s * FPS));
  for (let i = 0; i < cuantos; i++) {
    const t = suave((i + 1) / cuantos);
    const x = mezcla(de.x, a.x, t);
    const y = mezcla(de.y, a.y, t);
    await pagina.mouse.move(x, y);
    if (reloj) await pagina.clock.runFor(1000 / FPS);
    if (espera) await pagina.waitForTimeout(espera);
    await rodaje.foto(pagina, [x, y], forma);
  }
  return a;
}

const caja = async (loc) => {
  const r = await loc.boundingBox();
  return r && { x: r.x, y: r.y, w: r.width, h: r.height };
};

/* ------------------------------------------------------------------ fuentes */

const navegador = sinFuentes ? null : await chromium.launch({ channel: "msedge", headless: true });
const apagar = [];

/** La «pantalla» que se captura: un artículo con una gráfica (`pantallas/luz-cuadro.html`), a 1920 x 1080. */
async function escritorio() {
  const png = join(TRABAJO, "escritorio.png");
  const ctx = await navegador.newContext({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: ESCALA, colorScheme: "dark" });
  const p = await ctx.newPage();
  await p.goto(pathToFileURL(join(aqui, "pantallas", "luz-cuadro.html")).href, { waitUntil: "load" });
  await p.evaluate(() => document.fonts.ready);
  await p.waitForTimeout(300);
  const fig = await caja(p.locator('[data-demo="recorte"]'));
  await p.screenshot({ path: png });
  await ctx.close();
  const m = 14;
  const sel = { x: Math.round(fig.x - m), y: Math.round(fig.y - m), w: Math.round(fig.w + 2 * m), h: Math.round(fig.h + 2 * m) };
  return { png, fig, sel };
}

/** Plano 1: Win + Mayús + S (el overlay aparece sobre el artículo), se elige la gráfica y sale la barra. */
async function plano1(esc) {
  console.log("plano 1: la captura");
  const dir = await carpetaLimpia("1");
  const rodaje = new Rodaje(dir);
  const { sel } = esc;
  const esquina = { x: sel.x, y: sel.y };
  const fin = { x: sel.x + sel.w, y: sel.y + sel.h };
  const desde = { x: sel.x + sel.w * 0.62, y: sel.y + sel.h * 0.3 };

  // Antes del atajo: el artículo tal cual, con la flecha quieta encima.
  await ffmpeg(["-i", esc.png, "-q:v", "1", join(dir, "0000.jpg")]);
  rodaje.fotogramas.push({ img: "0000.jpg", raton: [desde.x, desde.y], forma: "flecha" });
  for (let i = 1; i < 6; i++) rodaje.repite([desde.x, desde.y], "flecha");

  const { url, apagar: parar } = await servirBanco([`--overlay=${esc.png}`, "--ancho=1920", "--alto=1080", "--idioma=en"]);
  apagar.push(parar);
  const ctx = await navegador.newContext({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: ESCALA, colorScheme: "dark" });
  const p = await ctx.newPage();
  // Las dos ventanas que el banco finge para probar el imán no están en esta pantalla.
  await p.route("**/overlay.html", async (ruta) => {
    const r = await ruta.fetch();
    const cuerpo = (await r.text()).replace(/"windows":\[[^\]]*\]/, '"windows":[]');
    await ruta.fulfill({ response: r, body: cuerpo });
  });
  await p.clock.install();
  await p.goto(url, { waitUntil: "load" });
  await p.waitForTimeout(800);
  await p.mouse.move(desde.x, desde.y);
  await p.clock.runFor(1200);
  await p.waitForTimeout(300);

  await tramo(p, rodaje, { de: desde, a: desde, s: 0.07, forma: "cruz" });
  await tramo(p, rodaje, { de: desde, a: esquina, s: 0.45, forma: "cruz" });
  await tramo(p, rodaje, { de: esquina, a: esquina, s: 0.1, forma: "cruz" });
  await p.mouse.down();
  await tramo(p, rodaje, { de: esquina, a: fin, s: 0.7, forma: "cruz" });
  await p.mouse.up();
  await p.clock.runFor(1000 / FPS);
  await tramo(p, rodaje, { de: fin, a: { x: fin.x + 26, y: fin.y + 18 }, s: 1.45, forma: "flecha" });
  // Dónde ha salido la barra: la caja que lleva el botón «Copy».
  const barra = await p.evaluate(() => {
    let el = [...document.querySelectorAll("button")].find((b) => /Copy/.test(b.textContent ?? ""));
    while (el && el.getBoundingClientRect().width < 250) el = el.parentElement;
    const r = el?.getBoundingClientRect();
    return r && { x: r.left, y: r.top, w: r.width, h: r.height };
  });
  console.log(`  la barra: ${JSON.stringify(barra)}`);
  await ctx.close();
  parar();

  // La cámara: empieza sobre la gráfica, se arrima a la esquina mientras se apunta y se abre con el arrastre hasta
  // que caben la selección y la barra.
  const total = rodaje.fotogramas.length / FPS;
  const abajo = barra ? Math.max(sel.y + sel.h, barra.y + barra.h) : sel.y + sel.h + 60;
  const izq = barra ? Math.min(sel.x, barra.x) : sel.x;
  const der = barra ? Math.max(sel.x + sel.w, barra.x + barra.w) : sel.x + sel.w;
  const ladoFinal = Math.max(der - izq, abajo - sel.y) + 50;
  const final = { x: (izq + der) / 2, y: (sel.y + abajo) / 2, lado: ladoFinal };
  const camara = [
    { t: 0, x: sel.x + sel.w * 0.5, y: sel.y + sel.h * 0.45, lado: ladoFinal * 0.95 },
    { t: 0.25, x: sel.x + sel.w * 0.5, y: sel.y + sel.h * 0.45, lado: ladoFinal * 0.95 },
    { t: 0.8, x: sel.x + 250, y: sel.y + 230, lado: 560 },
    { t: 0.9, x: sel.x + 250, y: sel.y + 230, lado: 560 },
    { t: 1.85, ...final },
    { t: total, ...final },
  ];
  await rodaje.guardar({ camara, ancho: 1920, alto: 1080 });
}

/** Plano 2: el editor con la captura; un clic en «Sunset» le pone el estilo de estudio, y la cámara va de la paleta
    al resultado. */
async function plano2(esc) {
  console.log("plano 2: el estudio");
  const dir = await carpetaLimpia("2");
  const rodaje = new Rodaje(dir);
  const { sel } = esc;
  const pngRecorte = join(TRABAJO, "recorte.png");
  await ffmpeg(["-i", esc.png, "-vf", `crop=${sel.w * ESCALA}:${sel.h * ESCALA}:${sel.x * ESCALA}:${sel.y * ESCALA}`, pngRecorte]);
  const V = { width: 1160, height: 1000 };
  const { url, apagar: parar } = await servirBanco([`--editor=${pngRecorte}`, "--fija", "--idioma=en", `--ancho=${V.width}`, `--alto=${V.height}`]);
  apagar.push(parar);
  const ctx = await navegador.newContext({ viewport: V, deviceScaleFactor: ESCALA, colorScheme: "dark", reducedMotion: "reduce" });
  const p = await ctx.newPage();
  await p.clock.install();
  await p.goto(url, { waitUntil: "load" });
  const atardecer = p.getByRole("button", { name: "Sunset", exact: true }).first();
  await atardecer.waitFor({ timeout: 15000 });
  await p.clock.runFor(1500);
  await p.waitForTimeout(800);
  const boton = await caja(atardecer);
  const lienzo = await p.evaluate(() => {
    const img = [...document.querySelectorAll("img, canvas")].map((e) => e.getBoundingClientRect()).sort((a, b) => b.width * b.height - a.width * a.height)[0];
    return img && { x: img.left, y: img.top, w: img.width, h: img.height };
  });
  console.log(`  el botón: ${JSON.stringify(boton)}, la imagen: ${JSON.stringify(lienzo)}`);
  const centroBoton = { x: boton.x + boton.w / 2, y: boton.y + boton.h / 2 };
  const desde = { x: boton.x - 170, y: boton.y + 120 };
  await p.mouse.move(desde.x, desde.y);
  await tramo(p, rodaje, { de: desde, a: desde, s: 0.2, forma: "flecha" });
  await tramo(p, rodaje, { de: desde, a: centroBoton, s: 0.6, forma: "flecha" });
  await tramo(p, rodaje, { de: centroBoton, a: centroBoton, s: 0.13, forma: "flecha" });
  const tClic = rodaje.fotogramas.length / FPS;
  await p.mouse.down();
  await p.clock.runFor(60);
  await p.mouse.up();
  await p.clock.runFor(400);
  await p.waitForTimeout(700);
  await p.clock.runFor(400);
  await p.waitForTimeout(300);
  await tramo(p, rodaje, { de: centroBoton, a: { x: centroBoton.x + 30, y: centroBoton.y + 90 }, s: 2.0, forma: "flecha", espera: 0 });
  // Lo que ocupa ahora la vista previa (la imagen con su fondo).
  const vista = await p.evaluate(() => {
    const el = [...document.querySelectorAll("div")]
      .filter((d) => /gradient/.test(getComputedStyle(d).backgroundImage))
      .map((d) => d.getBoundingClientRect())
      .filter((r) => r.width > 300)
      .sort((a, b) => a.width * a.height - b.width * b.height)[0];
    return el && { x: el.left, y: el.top, w: el.width, h: el.height };
  });
  console.log(`  el fondo: ${JSON.stringify(vista)}`);
  await ctx.close();
  parar();

  const total = rodaje.fotogramas.length / FPS;
  const obra = vista ?? lienzo;
  // El lienzo acaba donde empieza el panel de la derecha: el cuadrado de cierre no pasa de ahí.
  const finLienzo = boton.x - 20;
  const ladoFin = Math.min(Math.max(obra.w, obra.h) + 30, finLienzo);
  const fin = { x: Math.min(obra.x + obra.w / 2, finLienzo - ladoFin / 2), y: obra.y + obra.h / 2, lado: ladoFin };
  // Al principio, la paleta de fondos de cerca, sin la barra de arriba.
  const inicio = { x: V.width - 240, y: 52 + 240, lado: 480 };
  const camara = [
    { t: 0, ...inicio },
    { t: tClic + 0.35, ...inicio },
    { t: tClic + 1.55, ...fin },
    { t: total, ...fin },
  ];
  await rodaje.guardar({ camara, ancho: V.width, alto: V.height });
}

/** Un vídeo de 12 s «grabado» de una zona del artículo (la misma que se captura en el plano 1): la línea de la
    gráfica se dibuja y el puntero la sigue. Como en una grabación de winshotx, el puntero no va en la imagen sino en
    los datos de la sesión, y lo pinta el editor encima. Es lo que se recorta en los planos 3 y 4. */
async function videoDelArticulo(sel) {
  const mp4 = join(TRABAJO, "grabacion.mp4");
  const png = join(TRABAJO, "grabacion.png");
  const datos = join(TRABAJO, "grabacion.json");
  if (existsSync(mp4) && existsSync(png) && existsSync(datos)) return { mp4, png, ...JSON.parse(await readFile(datos, "utf8")) };
  const dir = await carpetaLimpia("grabacion");
  const ctx = await navegador.newContext({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: ESCALA, colorScheme: "dark" });
  const p = await ctx.newPage();
  await p.goto(pathToFileURL(join(aqui, "pantallas", "luz-cuadro.html")).href, { waitUntil: "load" });
  await p.evaluate(() => document.fonts.ready);
  await p.evaluate(() => {
    const svg = document.getElementById("grafica");
    const camino = [...svg.querySelectorAll("path")].find((c) => c.getAttribute("fill") === "none");
    const largo = camino.getTotalLength();
    camino.style.strokeDasharray = `${largo}`;
    const area = svg.querySelector('path[fill^="url"]');
    const puntos = [...svg.querySelectorAll("circle")];
    const textos = [...svg.querySelectorAll("text")].filter((t) => t.getAttribute("font-weight"));
    /** Pone la página en el segundo t y devuelve dónde está el puntero, en px de CSS de la pantalla. */
    window.__pon = (t) => {
      // 0-1 s quieto, 1-7 s se dibuja la línea, 7-12 s el puntero va a la cima y se queda.
      const k = Math.min(1, Math.max(0, (t - 1) / 6));
      camino.style.strokeDashoffset = `${largo * (1 - k)}`;
      area.style.opacity = String(Math.min(1, Math.max(0, (t - 6.5) / 1)));
      for (const e of [...puntos, ...textos]) e.style.opacity = String(Math.min(1, Math.max(0, (t - 7) / 0.6)));
      const pt = camino.getPointAtLength(largo * Math.max(k, 0.001));
      const m = svg.getScreenCTM();
      let x = m.a * pt.x + m.e + 10;
      let y = m.d * pt.y + m.f + 14;
      if (t > 7.5) {
        const cima = puntos[0].getBoundingClientRect();
        const q = Math.min(1, (t - 7.5) / 1.2);
        const s = q < 0.5 ? 4 * q * q * q : 1 - Math.pow(-2 * q + 2, 3) / 2;
        x = x + (cima.left + cima.width / 2 + 4 - x) * s;
        y = y + (cima.top + cima.height / 2 + 4 - y) * s;
      }
      return [x, y];
    };
  });
  const n = 12 * FPS;
  const cursor = [];
  for (let i = 0; i < n; i++) {
    const [x, y] = await p.evaluate((t) => window.__pon(t), i / FPS);
    cursor.push([Math.round((i * 1000) / FPS), Math.round((x - sel.x) * ESCALA), Math.round((y - sel.y) * ESCALA)]);
    await p.screenshot({ path: join(dir, `${String(i).padStart(4, "0")}.jpg`), type: "jpeg", quality: 95, clip: { x: sel.x, y: sel.y, width: sel.w, height: sel.h } });
  }
  await ctx.close();
  await ffmpeg(["-framerate", String(FPS), "-i", join(dir, "%04d.jpg"), "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "-c:v", "libx264", "-crf", "16", "-pix_fmt", "yuv420p", mp4]);
  await ffmpeg(["-i", join(dir, `${String(n - 1).padStart(4, "0")}.jpg`), png]);
  await writeFile(datos, JSON.stringify({ cursor }));
  console.log("  la grabación de la zona: hecha");
  return { mp4, png, cursor };
}

/**
 * La cámara de los zooms de la pista, como la contesta Rust (`session_camera`, que el banco no tiene): las mismas
 * cuentas que `tramos_a_mano`, `camara`, `siguiendo` y `recorte` de `src-tauri/src/encode/zoom.rs` y que
 * `muestras_de_camara` de `exporter.rs`, con sus valores de fábrica (450 ms de rampa, 600 quieto, el ratón medio de los
 * últimos 500 ms, una muestra cada 33 ms). Lo único que no lleva es la inercia del seguimiento (`avanzar`): el plano
 * pone el zoom donde el ratón ya está quieto, y ahí no mueve nada.
 */
const CAMARA_DE_RUST = `
(() => {
  const suave = (t) => { t = Math.min(1, Math.max(0, t)); return t * t * (3 - 2 * t); };
  const original = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = function (cmd, args) {
    if (cmd !== "session_camera") return original.call(this, cmd, args);
    (window.__llamadas ??= []).push({ cmd, args });
    const { ANCHO, ALTO, TOTAL, RASTRO } = window.__grabacion;
    const zooms = (args?.zooms ?? []).filter((z) => !z.lupa).slice().sort((a, b) => a.desdeMs - b.desdeMs);
    const tramos = [];
    for (const z of zooms) {
      const desde = tramos.length ? Math.max(z.desdeMs, tramos.at(-1).hasta) : z.desdeMs;
      const escala = Math.min(z.nivel, 4);
      if (z.hastaMs <= desde || escala < 1.01) continue;
      const largo = z.hastaMs - desde;
      const quieto = Math.min(600, Math.floor(largo / 3));
      const transicion = Math.min(450, Math.floor((largo - quieto) / 2));
      tramos.push({ desde, hasta: z.hastaMs, cerca: desde + transicion, lejos: z.hastaMs - transicion,
        x: Math.round(z.x * ANCHO), y: Math.round(z.y * ALTO), escala, fijo: z.modo === "fijo", instantaneo: z.instantaneo });
    }
    const muestras = [];
    for (let ms = 0; ms <= TOTAL; ms += 33) {
      const t = tramos.find((q) => ms >= q.desde && ms <= q.hasta);
      if (!t) { muestras.push({ ms, x1: 0, y1: 0, x2: 1, y2: 1 }); continue; }
      const cuanto = t.instantaneo ? 1 : ms < t.cerca ? suave((ms - t.desde) / Math.max(1, t.cerca - t.desde))
        : ms <= t.lejos ? 1 : 1 - suave((ms - t.lejos) / Math.max(1, t.hasta - t.lejos));
      const escala = 1 + (t.escala - 1) * cuanto;
      let cx = t.x, cy = t.y;
      if (!t.fijo && escala > 1.001) {
        const desde = Math.max(0, ms - 500);
        let sx = 0, sy = 0, peso = 0;
        for (const [tm, x, y] of RASTRO) {
          if (tm < desde || tm > ms) continue;
          const cerca = (tm - desde) / 500;
          const w = 0.15 + cerca * cerca;
          sx += x * w; sy += y * w; peso += w;
        }
        if (peso > 0) { cx = Math.round(sx / peso); cy = Math.round(sy / peso); }
      }
      if (escala <= 1.001) { muestras.push({ ms, x1: 0, y1: 0, x2: 1, y2: 1 }); continue; }
      const e = Math.max(1, escala);
      const w = Math.min(ANCHO, Math.max(2, Math.round(ANCHO / e)));
      const h = Math.min(ALTO, Math.max(2, Math.round(ALTO / e)));
      const x = Math.min(ANCHO - w, Math.max(0, cx - Math.trunc(w / 2)));
      const y = Math.min(ALTO - h, Math.max(0, cy - Math.trunc(h / 2)));
      muestras.push({ ms, x1: x / ANCHO, y1: y / ALTO, x2: (x + w) / ANCHO, y2: (y + h) / ALTO });
    }
    return Promise.resolve(muestras);
  };
})();
`;

/** Abre el editor de vídeo con la grabación del artículo. */
async function editorDeVideo(V, sel) {
  const { mp4, png, cursor } = await videoDelArticulo(sel);
  const cabecera = await readFile(png);
  const medida = { width: cabecera.readUInt32BE(16), height: cabecera.readUInt32BE(20) };
  const { url, apagar: parar } = await servirBanco([`--editor=${png}`, `--video=${mp4}`, "--duracion=12", "--idioma=en", `--ancho=${V.width}`, `--alto=${V.height}`]);
  apagar.push(parar);
  const ctx = await navegador.newContext({ viewport: V, deviceScaleFactor: ESCALA, colorScheme: "dark", reducedMotion: "reduce" });
  const p = await ctx.newPage();
  // El ratón de la grabación en vez del de mentira del banco (que cruza la pantalla en horizontal), y sin su clic.
  await p.route(/editor\.html/, async (ruta) => {
    const r = await ruta.fetch();
    const antes = await r.text();
    const cuerpo = antes.replace(/"cursor":\[\[[\d,\[\]]*\]\]/, `"cursor":${JSON.stringify(cursor)}`).replace(/"clics":\[[^\]]*\]/, '"clics":[]');
    if (cuerpo === antes) throw new Error("el banco ya no lleva el ratón de la sesión donde se esperaba");
    const datos = { ANCHO: medida.width, ALTO: medida.height, TOTAL: 12000, RASTRO: cursor };
    const conCamara = cuerpo.replace("</head>", `<script>window.__grabacion = ${JSON.stringify(datos)};${CAMARA_DE_RUST}</script></head>`);
    await ruta.fulfill({ response: r, body: conCamara });
  });
  await p.goto(url, { waitUntil: "load" });
  await p.locator("[data-pista]").waitFor({ timeout: 15000 });
  await p.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 2);
  await p.waitForTimeout(800);
  return { p, ctx, parar };
}

/** Espera a que el vídeo de la vista previa haya terminado de saltar (lo que enseña al arrastrar un asa). */
const quieto = (p) =>
  p.evaluate(
    () =>
      new Promise((ok) => {
        const v = document.querySelector("video");
        if (!v || !v.seeking) return requestAnimationFrame(() => requestAnimationFrame(ok));
        v.addEventListener("seeked", () => requestAnimationFrame(() => requestAnimationFrame(ok)), { once: true });
        setTimeout(ok, 500);
      }),
  );

/** Plano 3: se coge el borde azul de la línea de tiempo y se arrastra: la grabación se recorta y la vista previa
    enseña por dónde va el corte. */
async function plano3(esc) {
  console.log("plano 3: recortar el vídeo");
  const dir = await carpetaLimpia("3");
  const rodaje = new Rodaje(dir);
  const V = { width: 1160, height: 1000 };
  const { p, ctx, parar } = await editorDeVideo(V, esc.sel);
  const tira = await caja(p.locator("[data-pista]"));
  const asa = await caja(p.getByRole("slider", { name: /Start|Principio/ }).first());
  console.log(`  la tira: ${JSON.stringify(tira)}, el asa: ${JSON.stringify(asa)}`);
  const enAsa = { x: asa.x + asa.w / 2, y: asa.y + asa.h / 2 };
  const desde = { x: enAsa.x + 160, y: enAsa.y - 120 };
  const hasta = { x: tira.x + tira.w * 0.42, y: enAsa.y };
  await p.mouse.move(desde.x, desde.y);
  const paso = async (de, a, s, forma, conVideo) => {
    const cuantos = Math.max(1, Math.round(s * FPS));
    for (let i = 0; i < cuantos; i++) {
      const t = suave((i + 1) / cuantos);
      const x = mezcla(de.x, a.x, t);
      const y = mezcla(de.y, a.y, t);
      await p.mouse.move(x, y);
      if (conVideo) await quieto(p);
      await rodaje.foto(p, [x, y], forma);
    }
  };
  await paso(desde, desde, 0.15, "flecha");
  await paso(desde, enAsa, 0.55, "flecha");
  await paso(enAsa, enAsa, 0.12, "lados");
  await p.mouse.down();
  await paso(enAsa, hasta, 1.3, "lados", true);
  await p.mouse.up();
  await quieto(p);
  await p.waitForTimeout(300);
  await paso(hasta, { x: hasta.x + 8, y: hasta.y + 30 }, 0.7, "flecha", true);
  const vista = await caja(p.locator("video").first());
  console.log(`  la vista previa: ${JSON.stringify(vista)}`);
  await ctx.close();
  parar();
  const total = rodaje.fotogramas.length / FPS;
  // De cerca al asa, y al arrastrar se abre hacia arriba para ver la vista previa encima de la tira.
  const cerca = { x: enAsa.x + 200, y: tira.y - 110, lado: 600 };
  const arriba = vista.y - 10;
  const anchoLienzo = vista.x * 2 + vista.w;
  const lado = Math.min(anchoLienzo, tira.y + tira.h + 50 - arriba);
  const lejos = { x: anchoLienzo / 2, y: arriba + lado / 2, lado };
  const camara = [
    { t: 0, ...cerca },
    { t: 0.85, ...cerca },
    { t: 2.2, ...lejos },
    { t: total, ...lejos },
  ];
  await rodaje.guardar({ camara, ancho: V.width, alto: V.height });
}

/** Plano 4: un clic en la pista de zooms pone uno donde el puntero de la grabación se para (la cima de la gráfica), y al
    llevar el cabezal por su principio la vista previa se acerca sola, con su curva. */
async function plano4(esc) {
  console.log("plano 4: el zoom");
  const dir = await carpetaLimpia("4");
  const rodaje = new Rodaje(dir);
  const V = { width: 1160, height: 1000 };
  const { p, ctx, parar } = await editorDeVideo(V, esc.sel);
  const tira = await caja(p.locator("[data-pista]"));
  const pistaZoom = await caja(p.locator("[data-pista-zoom]"));
  // La vista previa, antes de acercarse (con el zoom, el vídeo mide el doble) y antes de que el panel del zoom lo suba
  // todo: de aquí sale dónde acaba el lienzo, que el cuadrado no pasa.
  const vista0 = await caja(p.locator("video").first());
  const anchoLienzo = vista0.x * 2 + vista0.w;
  const xEn = (t, caja = tira) => caja.x + (caja.w * t) / 12;
  // Un clic pone un bloque de 2 s centrado en él: de 9 a 11 s, con el puntero ya quieto en la cima desde los 8,7.
  const enZoom = { x: xEn(10), y: pistaZoom.y + pistaZoom.h / 2 };
  const desde = { x: enZoom.x - 230, y: enZoom.y - 190 };
  await p.mouse.move(desde.x, desde.y);
  const paso = async (de, a, s, forma, conVideo, curva = suave) => {
    const cuantos = Math.max(1, Math.round(s * FPS));
    for (let i = 0; i < cuantos; i++) {
      const t = curva((i + 1) / cuantos);
      const x = mezcla(de.x, a.x, t);
      const y = mezcla(de.y, a.y, t);
      await p.mouse.move(x, y);
      if (conVideo) await quieto(p);
      else await p.waitForTimeout(16);
      await rodaje.foto(p, [x, y], forma);
    }
  };
  await paso(desde, desde, 0.1, "flecha");
  await paso(desde, enZoom, 0.45, "flecha");
  await p.mouse.down();
  await p.mouse.up();
  await p.locator("[data-zoom]").first().waitFor();
  await p.waitForTimeout(400);
  const bloque = await caja(p.locator("[data-zoom]").first());
  // El panel del zoom sale debajo y lo sube todo: se mide otra vez.
  const tira2 = await caja(p.locator("[data-pista]"));
  const pistaZoom2 = await caja(p.locator("[data-pista-zoom]"));
  console.log(`  el zoom: ${JSON.stringify(bloque)}, la tira: ${JSON.stringify(tira2)}`);
  const vista = await caja(p.locator("video").first());
  console.log(`  la vista previa, sin acercar: ${JSON.stringify(vista)}`);
  const aqui2 = { x: enZoom.x, y: pistaZoom2.y + pistaZoom2.h / 2 };
  await paso(aqui2, aqui2, 0.2, "flecha");
  // El cabezal va a la velocidad del vídeo (un segundo de grabación por segundo), como al reproducir: así la rampa
  // del zoom (450 ms) dura lo que dura de verdad y no pasa de golpe.
  const enTira0 = { x: xEn(8.6, tira2), y: tira2.y + tira2.h / 2 };
  const enTira1 = { x: xEn(10.0, tira2), y: enTira0.y };
  await paso(aqui2, enTira0, 0.35, "flecha");
  await p.mouse.down();
  await quieto(p);
  await paso(enTira0, enTira1, 1.4, "flecha", true, (t) => t);
  await p.mouse.up();
  await quieto(p);
  await paso(enTira1, enTira1, 0.2, "flecha", true);
  const camaras = await p.evaluate(() => (window.__llamadas ?? []).filter((l) => l.cmd === "session_camera").length);
  console.log(`  session_camera pedida ${camaras} veces`);
  if (camaras === 0) throw new Error("el editor no ha pedido la cámara del zoom: la vista previa no se ha acercado");
  await ctx.close();
  parar();
  const total = rodaje.fotogramas.length / FPS;
  const abajo = pistaZoom2.y + pistaZoom2.h + 12;
  const arriba = vista.y - 10;
  const lado = Math.min(anchoLienzo, abajo - arriba);
  const todo = { x: anchoLienzo / 2, y: abajo - lado / 2, lado };
  const cerca = { x: Math.min(enZoom.x - 60, anchoLienzo - 260), y: pistaZoom.y - 30, lado: 520 };
  const camara = [
    { t: 0, ...cerca },
    { t: 0.7, ...cerca },
    { t: 1.45, ...todo },
    { t: total, ...todo },
  ];
  await rodaje.guardar({ camara, ancho: V.width, alto: V.height });
}

/* ------------------------------------------------------------------ cámara */

const NOMBRES = {
  1: "01-captura-con-atajo-seleccion-y-barra.mp4",
  2: "02-editor-estilo-estudio.mp4",
  3: "03-video-recortandose.mp4",
  4: "04-video-con-zoom.mp4",
};

async function componer(n) {
  const dir = join(TRABAJO, String(n));
  const plano = JSON.parse(await readFile(join(dir, "plano.json"), "utf8"));
  const salidaFotos = join(dir, "cuadrado");
  await rm(salidaFotos, { recursive: true, force: true });
  await mkdir(salidaFotos, { recursive: true });

  const servidor = createServer(async (req, res) => {
    try {
      const nombre = decodeURIComponent(new URL(req.url, "http://x").pathname.slice(1));
      res.writeHead(200, { "Content-Type": "image/jpeg" });
      res.end(await readFile(join(dir, nombre)));
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((ok) => servidor.listen(0, "127.0.0.1", ok));
  const base = `http://127.0.0.1:${servidor.address().port}/`;
  const nav = await chromium.launch({ channel: "msedge", headless: true });
  const p = await nav.newPage({ viewport: { width: LADO, height: LADO } });
  await p.setContent(`<body style="margin:0;background:#000"><canvas id="c" width="${LADO}" height="${LADO}"></canvas></body>`);

  /** Dónde está la cámara en el segundo t: entre dos puntos clave, con la curva suave. */
  const camaraEn = (t) => {
    const k = plano.camara;
    if (t <= k[0].t) return k[0];
    for (let i = 0; i < k.length - 1; i++) {
      if (t <= k[i + 1].t) {
        const u = suave((t - k[i].t) / (k[i + 1].t - k[i].t || 1));
        return { x: mezcla(k[i].x, k[i + 1].x, u), y: mezcla(k[i].y, k[i + 1].y, u), lado: mezcla(k[i].lado, k[i + 1].lado, u) };
      }
    }
    return k.at(-1);
  };

  for (let i = 0; i < plano.fotogramas.length; i++) {
    const f = plano.fotogramas[i];
    const c = camaraEn(i / FPS);
    const lado = Math.min(c.lado, plano.ancho, plano.alto);
    // Que el cuadrado no se salga de la ventana.
    const x0 = Math.min(Math.max(c.x - lado / 2, 0), plano.ancho - lado);
    const y0 = Math.min(Math.max(c.y - lado / 2, 0), plano.alto - lado);
    await p.evaluate(
      async ({ src, x0, y0, lado, escala, raton, forma, L }) => {
        const img = (window.__img ??= {});
        if (!img[src]) {
          const im = new Image();
          im.src = src;
          await im.decode();
          img[src] = im;
          for (const k of Object.keys(img)) if (k !== src) delete img[k];
        }
        const ctx = document.getElementById("c").getContext("2d");
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(img[src], x0 * escala, y0 * escala, lado * escala, lado * escala, 0, 0, L, L);
        if (!raton || !forma) return;
        const z = L / lado;
        const px = (raton[0] - x0) * z;
        const py = (raton[1] - y0) * z;
        ctx.save();
        ctx.translate(px, py);
        if (forma === "flecha") {
          const s = (24 / 19) * z;
          ctx.scale(s, s);
          ctx.translate(-1, -1);
          const camino = new Path2D("M1 1v15.2l3.6-3.4 2.4 5.4 2.3-1-2.3-5.3H12z");
          ctx.lineJoin = "round";
          ctx.lineWidth = 0.9;
          ctx.fillStyle = "#fff";
          ctx.strokeStyle = "#000";
          ctx.fill(camino);
          ctx.stroke(camino);
        } else if (forma === "cruz") {
          const s = z;
          ctx.lineCap = "butt";
          ctx.strokeStyle = "#000";
          ctx.lineWidth = 3.4 * s;
          ctx.beginPath();
          ctx.moveTo(0, -12 * s); ctx.lineTo(0, 12 * s); ctx.moveTo(-12 * s, 0); ctx.lineTo(12 * s, 0);
          ctx.stroke();
          ctx.strokeStyle = "#fff";
          ctx.lineWidth = 1.4 * s;
          ctx.beginPath();
          ctx.moveTo(0, -11 * s); ctx.lineTo(0, 11 * s); ctx.moveTo(-11 * s, 0); ctx.lineTo(11 * s, 0);
          ctx.stroke();
        } else if (forma === "lados") {
          // El puntero de Windows para estirar en horizontal (la flecha doble).
          const s = z;
          const camino = new Path2D("M-11 0 L-5 -6 L-5 -2.2 L5 -2.2 L5 -6 L11 0 L5 6 L5 2.2 L-5 2.2 L-5 6 Z");
          ctx.scale(s, s);
          ctx.lineJoin = "round";
          ctx.lineWidth = 1.2;
          ctx.fillStyle = "#fff";
          ctx.strokeStyle = "#000";
          ctx.stroke(camino);
          ctx.fill(camino);
        }
        ctx.restore();
      },
      { src: base + f.img, x0, y0, lado, escala: plano.escala, raton: f.raton, forma: f.forma, L: LADO },
    );
    await p.locator("#c").screenshot({ path: join(salidaFotos, `${String(i).padStart(4, "0")}.png`) });
  }
  await nav.close();
  servidor.close();
  await mkdir(SALIDA, { recursive: true });
  const mp4 = join(SALIDA, NOMBRES[n]);
  await ffmpeg([
    "-framerate", String(FPS), "-i", join(salidaFotos, "%04d.png"),
    "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-pix_fmt", "yuv420p", "-r", String(FPS), "-movflags", "+faststart", mp4,
  ]);
  console.log(`  -> ${mp4} (${(plano.fotogramas.length / FPS).toFixed(2)} s)`);
}

/* ------------------------------------------------------------------ todo */

try {
  await mkdir(TRABAJO, { recursive: true });
  if (!sinFuentes) {
    const esc = await escritorio();
    if (quiero(1)) await plano1(esc);
    if (quiero(2)) await plano2(esc);
    if (quiero(3)) await plano3(esc);
    if (quiero(4)) await plano4(esc);
  }
  for (const n of [1, 2, 3, 4]) if (quiero(n) && existsSync(join(TRABAJO, String(n), "plano.json"))) await componer(n);
} finally {
  for (const parar of apagar) parar();
  await navegador?.close();
}
