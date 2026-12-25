/**
 * Abre y cierra la pantalla de captura muchas veces seguidas con el ratón moviéndose, en Edge
 * sin ventana (el motor de WebView2), y mira que la página siga viva.
 *
 *   pnpm build
 *   node scripts/probar-overlay.mjs
 *   node scripts/probar-overlay.mjs --vueltas=300 --foto=<archivo.png>
 *   node scripts/probar-overlay.mjs --dist=<otra carpeta> --sin-lupa    para comparar
 *
 * Existe por el fallo del 25-dic-2026: «se pone en negro la pantalla del portátil cuando lo uso».
 * Al cerrar, el lienzo se vaciaba con la lupa todavía puesta. Si había un movimiento del ratón a
 * medio pintar, la lupa dibujaba desde un lienzo de tamaño cero, el navegador lanzaba un error y
 * React quitaba la página entera. Como la ventana se reutiliza, todas las capturas siguientes
 * en esa pantalla salían en negro, sin Escape, hasta reiniciar la app.
 *
 * Es una carrera de unos milisegundos, y por eso el momento de cerrar cambia en cada vuelta.
 * Sale con 0 si la página aguanta todas y con 1 si no. No abre nada en el escritorio.
 */
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const args = process.argv.slice(2);
const DIST =
  args.find((a) => a.startsWith("--dist="))?.slice(7) ??
  join(resolve(dirname(fileURLToPath(import.meta.url)), ".."), "dist");
const vueltas = Number(args.find((a) => a.startsWith("--vueltas="))?.slice(10) ?? 200);
const foto = args.find((a) => a.startsWith("--foto="))?.slice(7) ?? null;
const ANCHO = 1536;
const ALTO = 960;

if (!existsSync(join(DIST, "overlay.html"))) {
  console.error("no hay dist/ con el overlay: corre antes `pnpm build`");
  process.exit(1);
}

const MONITOR = { id: 0, label: "PORTÁTIL", x: 0, y: 0, width: ANCHO, height: ALTO, scale: 1, isPrimary: true };
const PAYLOAD = {
  monitor: MONITOR,
  monitores: [MONITOR],
  generation: 1,
  windows: [],
  // La lupa puesta, que es como viene de fábrica: sin ella no hay fallo que ver.
  settings: { captureFlow: "instant", showMagnifier: !args.includes("--sin-lupa"), fps: 30, language: "es" },
  intent: "capture",
  screenNumber: 1,
  screenCount: 1,
  lastRegion: null,
  recording: false,
};

/** El Rust de mentira. `__manda` entrega un evento como lo hace Tauri: llamando al oyente. */
const MOCK = `<script>
(() => {
  const oyentes = {};
  let siguiente = 1;
  window.__listos = [];
  window.__manda = (evento, payload) => {
    for (const id of oyentes[evento] ?? []) window["_" + id]({ event: evento, id, payload });
  };
  // La pantalla congelada, clara: si la página se rompe, lo que queda es negro.
  const congelada = (async () => {
    const lienzo = new OffscreenCanvas(${ANCHO}, ${ALTO});
    const c = lienzo.getContext("2d");
    c.fillStyle = "#ffcc66";
    c.fillRect(0, 0, ${ANCHO}, ${ALTO});
    return (await lienzo.convertToBlob({ type: "image/png" })).arrayBuffer();
  })();
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "overlay-0" }, currentWebview: { windowLabel: "overlay-0", label: "overlay-0" } },
    convertFileSrc: (p) => p,
    transformCallback: (cb) => { const id = siguiente++; window["_" + id] = cb; return id; },
    invoke: async (cmd, a) => {
      if (cmd === "plugin:event|listen") { (oyentes[a.event] ??= []).push(a.handler); return a.handler; }
      if (cmd === "overlay_bootstrap") return ${JSON.stringify(PAYLOAD)};
      if (cmd === "freeze_png") return (await congelada).slice(0);
      if (cmd === "overlay_listo") window.__listos.push(a.generation);
      if (cmd === "plugin:window|cursor_position") return { x: 700, y: 400 };
      return null;
    },
  };
})();
</script>`;

const TIPOS = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const server = createServer(async (req, res) => {
  const ruta = decodeURIComponent(new URL(req.url, "http://x").pathname);
  // El icono de la pestaña, que Edge pide solo: sin esto sale como un error de la página.
  if (ruta === "/favicon.ico") return void res.writeHead(204).end();
  const archivo = join(DIST, ruta);
  try {
    let cuerpo = await readFile(archivo);
    if (extname(archivo) === ".html") cuerpo = String(cuerpo).replace("<head>", "<head>" + MOCK);
    res.writeHead(200, { "Content-Type": TIPOS[extname(archivo)] ?? "application/octet-stream" });
    res.end(cuerpo);
  } catch {
    res.writeHead(404).end("no está");
  }
});
await new Promise((listo) => server.listen(0, "127.0.0.1", listo));

const navegador = await chromium.launch({ channel: "msedge", headless: true });
const pagina = await navegador.newPage({ viewport: { width: ANCHO, height: ALTO } });
const errores = [];
pagina.on("pageerror", (e) => errores.push(e.message));
// Y los que recoge `RedDelOverlay`: la página se recupera sola, pero el error está ahí.
pagina.on("console", (m) => m.type() === "error" && errores.push(m.text()));
await pagina.goto(`http://127.0.0.1:${server.address().port}/overlay.html?monitor=0`);

/** Si esa captura ha avisado a Rust de que está pintada: sin el aviso, la ventana sale en negro. */
const avisa = (generacion) =>
  pagina
    .waitForFunction((g) => window.__listos.includes(g), generacion, { timeout: 2000, polling: 5 })
    .then(() => true, () => false);

let rota = 0;
let generacion = 1;
if (!(await avisa(generacion))) rota = 1;
for (let vuelta = 1; vuelta <= vueltas && !rota; vuelta++) {
  // El ratón no para, y el cierre llega en medio, cada vez en un momento distinto.
  const cierre = pagina.evaluate(
    ([g, ms]) => new Promise((r) => setTimeout(() => (window.__manda("winshotx://overlay-hide", g), r()), ms)),
    [generacion, (vuelta * 7) % 40],
  );
  for (let paso = 0; paso < 12; paso++) {
    await pagina.mouse.move(300 + ((vuelta * 13 + paso * 29) % 900), 200 + ((vuelta * 7 + paso * 17) % 600));
  }
  await cierre;
  generacion += 2;
  await pagina.evaluate((p) => window.__manda("winshotx://overlay-show", p), { ...PAYLOAD, generation: generacion });
  if (!(await avisa(generacion))) rota = vuelta;
}

if (foto) await pagina.screenshot({ path: foto });
const vacia = await pagina.evaluate(() => document.getElementById("root").childElementCount === 0);
await navegador.close();
server.close();

if (rota || vacia || errores.length > 0) {
  console.log(`  MAL   ${rota ? `rota en la vuelta ${rota} de ${vueltas}` : "ha dado errores"}; la página ${vacia ? "se ha quedado VACÍA (se ve negro)" : "sigue puesta"}`);
  for (const e of new Set(errores)) console.log(`        ${e}`);
  process.exitCode = 1;
} else {
  console.log(`  BIEN  ${vueltas} capturas abiertas y cerradas con el ratón en marcha, y la página sigue viva`);
}
