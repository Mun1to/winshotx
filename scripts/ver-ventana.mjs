/**
 * Fotografía la ventana principal sin abrir la app ni tocar el escritorio de nadie.
 *
 *   pnpm build
 *   node scripts/ver-ventana.mjs ajustes.png
 *   node scripts/ver-ventana.mjs bienvenida.png --bienvenida
 *   node scripts/ver-ventana.mjs estrecho.png --ancho=780
 *   node scripts/ver-ventana.mjs menu.png --menu --ancho=284 --escala=2
 *   node scripts/ver-ventana.mjs pendiente.png --tecla-pendiente
 *   node scripts/ver-ventana.mjs grabar.png --seccion=grabar --anillo
 *   node scripts/ver-ventana.mjs otros.png --seccion=grabar --anillo --otros-grabadores
 *   node scripts/ver-ventana.mjs tienda.png --seccion=teclas --tienda
 *   node scripts/ver-ventana.mjs barra.png --barra-scroll --escala=2
 *
 * Sirve el bundle DE VERDAD de `dist/` y le cuela un `__TAURI_INTERNALS__` de mentira en
 * el <head>, antes del script de la app, para que los `invoke` contesten datos fijos.
 * Después un Chrome sin ventana lo fotografía. Así se ve una pantalla igual que la ve el
 * usuario, con su CSS y su React reales, y no hay que lanzarle la app a nadie por encima
 * de lo que esté haciendo.
 *
 *   node scripts/ver-ventana.mjs anclada.png --anclada=recorte.png --ancho=520 --alto=340
 *   node scripts/ver-ventana.mjs editor.png --editor=fotograma.png --ancho=1180 --alto=760
 *   node scripts/ver-ventana.mjs editor.png --editor=x.png --video=previa.mp4
 *   node scripts/ver-ventana.mjs editor.png --editor=x.png --video=previa.mp4 --pistas
 *   node scripts/ver-ventana.mjs editor.png --editor=x.png --recorte=200,120,420,300
 *   node scripts/ver-ventana.mjs overlay.png --overlay=escritorio.png
 *   node scripts/ver-ventana.mjs overlay.png --overlay=x.png --raton=300,260 --grabar
 *   node scripts/ver-ventana.mjs overlay.png --overlay=x.png --seleccion=200,180,600,380
 *   node scripts/ver-ventana.mjs overlay.png --overlay=x.png --tecla=p
 *   node scripts/ver-ventana.mjs --overlay=escritorio.png --servir
 *
 * Cubre la ventana principal (bienvenida y ajustes) y, con --overlay, la de selección: ahí
 * hay que darle un PNG que haga de pantalla congelada, porque el overlay se dibuja encima
 * de una foto del escritorio. Y con --editor, la del editor, con una sesión de mentira
 * montada alrededor de ese único fotograma.
 */
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { existsSync, readFileSync } from "node:fs";
import { join, extname, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { spawn } from "node:child_process";

const RAIZ = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DIST = join(RAIZ, "dist");

const args = process.argv.slice(2);
const bandera = (nombre, pordefecto) => {
  const encontrada = args.find((a) => a.startsWith(`--${nombre}=`));
  return encontrada ? encontrada.split("=")[1] : pordefecto;
};

const salida = resolve(args.find((a) => !a.startsWith("--")) ?? "ventana.png");
const bienvenida = args.includes("--bienvenida");
// La ventana principal (ajustes y bienvenida) mide 900 x 723 por dentro desde S40
// (15-nov-2026), siempre, salvo que alguien la estire: son `ANCHO_VENTANA` y `ALTO_VENTANA` de
// `src/lib/ventanaFija.ts`, y los de `tauri.conf.json`.
const ancho = bandera("ancho", "900");
// El alto de la foto. Sin --alto el banco hace lo que la app: una primera pasada sin foto en
// la que la página se pone a su tamaño (`setSize`, que aquí se apunta; en una pantalla baja,
// --zona, se encoge a la zona útil), y la foto a ese alto. Con --alto=N se fuerza, por ejemplo
// para ver una ventana que alguien ha estirado o encogido a mano.
//
// El alto de la foto tiene que ser el de la ventana de verdad: estuvo en 640 mientras la
// ventana medía 510, y una sección que se salía por abajo parecía caber. Las demás ventanas
// no piden nada y van a 760 si no se dice otra cosa.
const altoForzado = bandera("alto", null);
const alto = altoForzado ?? "760";
// El alto útil de la pantalla de mentira, en px lógicos (sin la barra de tareas): para ver
// qué pasa en una pantalla baja, como un portátil de 768 al 125 % (--zona=566 --escala=1.25).
const zona = Number(bandera("zona", "1032"));
// Win+Mayús+S pedida pero todavía no conseguida, que es cuando sale el botón de aplicar.
const teclaPendiente = args.includes("--tecla-pendiente");
// El anillo de los últimos segundos, encendido: con él apagado la sección no cuenta nada.
const anillo = args.includes("--anillo");
// Cuántos segundos guarda el anillo (15, 30 o 60). El dibujo de «Así va a salir» cambia con
// ellos: a 15 la llave de lo guardado es la más estrecha, y es donde «hace 15 s» y «ahora»
// tienen menos sitio.
const segundosAnillo = Number(bandera("segundos", "30"));
// Ruta de un PNG que hará de pantalla congelada; si viene, se fotografía el overlay.
const overlay = bandera("overlay", null);
// Dónde dejar el puntero, para ver lo que solo aparece al pasar por encima. Ojo: son
// eventos de puntero de mentira, así que despiertan lo que decide un componente al
// recibirlos, y NO el `:hover` de CSS, que solo lo enciende un ratón de verdad.
const raton = bandera("raton", null);
// Deja el servidor levantado y escribe la URL en vez de fotografiar, para poder atacar la
// misma pantalla con Playwright, que sí mueve el ratón de verdad y enciende el hover.
const servir = args.includes("--servir");
// Abre como si se hubiera pulsado el atajo de grabar, no el de capturar.
const grabar = args.includes("--grabar");
// Un recorte ya hecho, "x,y,ancho,alto", para ver lo que sale despues de soltar.
const seleccion = bandera("seleccion", null);
// Una tecla que pulsar al cargar, para llegar a lo que solo se ve tras pulsarla.
const tecla = bandera("tecla", null);
// Cuántas veces se avanza en la bienvenida antes de la foto, para mirar los pasos de
// dentro: son los que hay que recomprobar cada vez que se le añade algo a uno.
const paso = bandera("paso", null);
// En qué parada del tour guiado se hace la foto (0 = la primera). Arranca el tour desde
// su botón de «Ayuda y winshotx» y avanza con la flecha derecha, igual que una persona.
const tour = bandera("tour", null);
// Qué apartado de los ajustes se abre: capturar, despues, grabar, ultimos, historial, teclas,
// app o ayuda (los de `src/components/settings/mapaDeAjustes.ts`).
const seccion = bandera("seccion", null);
// Como si la ventana se hubiera abierto sola despues de actualizar: abre en «Ayuda y
// winshotx» y la cabecera dice a que version se ha actualizado.
const actualizado = args.includes("--actualizado");
// NVIDIA y la Barra de juego grabando a la vez que el anillo: la única forma de ver su aviso
// debajo de «Grabar siempre lo último», porque en una máquina sin ellos no sale.
//
// **Esta foto sale de dos maneras, y las dos valen** (20-nov-2026, el mismo `dist` repetido): sus
// filas llegan tarde y hacen que sobre contenido, y el desvanecido de abajo (`useSobra`, con un
// ResizeObserver) unas veces entra antes de la foto y otras no, porque con el reloj virtual el
// observador solo avisa al pintar. Sin él: md5 `b1048224…`; con él: `8cda4633…` (los 9 px de abajo
// de la tarjeta del dibujo, 1 a 3 tonos más oscuros). La geometría es la misma, medida con Playwright.
// `--run-all-compositor-stages-before-draw` no lo arregla.
const otros = args.includes("--otros-grabadores");
// Un Windows sin la captura moderna, que es la unica forma de ver el aviso de
// «Este Windows usa la captura antigua»: con el de verdad nunca sale.
const sinModerna = args.includes("--sin-captura-moderna");
// La copia de la Microsoft Store, que no puede quitarle Impr Pant ni Win+Mayús+S a Windows: la
// única forma de ver cómo lo dicen los ajustes y la bienvenida (trampa 54).
const tienda = args.includes("--tienda");
// Con que tema se pinta la ventana: sistema, claro u oscuro.
const tema = bandera("tema", "oscuro");
// Y en que idioma: sistema, es, en, zh o ru.
const idioma = bandera("idioma", "es");
// Los segundos de la cuenta atrás del temporizador; si viene, se fotografía esa ventanita.
const cuenta = bandera("cuenta", null);
// Un PNG que hará de captura anclada; si viene, se fotografía esa ventana flotante.
const anclada = bandera("anclada", null);
// La barrita de la captura con scroll («Parar», Esc y la X). Mide 420x52, pero el navegador
// sin ventana no baja de unos 500 de ancho, así que sale algo más ancha que de verdad.
const barraScroll = args.includes("--barra-scroll");
// Y otro que hará de fotograma del editor, con una sesión de mentira alrededor.
const editor = bandera("editor", null);
// Un MP4 de verdad que haga de vista previa ya escrita. Sin él, el editor sale como
// sale lo rescatado del anillo: con la imagen puesta y el vídeo todavía en camino.
const video = bandera("video", null);
// El editor de una CAPTURA, que es un solo fotograma y no se reproduce: sale sin tira de
// miniaturas y sin nada que prometa un vídeo. Es otra pantalla y hay que poder mirarla.
const fija = args.includes("--fija");
// Lo que dura la grabación de mentira, en segundos, a 30 fotogramas por segundo. Con
// --duracion=600 se mira la línea de tiempo con diez minutos dentro, que es donde la tira
// de antes medía un millón de píxeles.
const duracion = Number(bandera("duracion", "1.333"));
const CUANTOS = fija ? 1 : Math.max(1, Math.round(duracion * 30));
// El menú de la bandeja, que es su propia ventana y no se puede fotografiar de otro modo
// sin abrirle la app encima a alguien.
const menu = args.includes("--menu");
// Un marco de recorte ya colocado dentro del editor: "x,y,ancho,alto" en píxeles de la foto.
const recorte = bandera("recorte", null);
// S40: el tamaño que alguien le dio a mano a la ventana la última vez, "ancho,alto" en px
// lógicos (`ventanaAjustes` en los ajustes): la ventana abre así en vez de a 900 x 723.
const guardada = bandera("guardada", null);
// S40: el historial con N capturas, para ver que baja con la rueda dentro sin agrandar nada.
// Salen sin miniatura (el icono de foto), que para medir la rejilla basta.
const historialLleno = Number(bandera("historial", "0"));
// En vez de una foto, escupe el DOM ya montado. Para cuando lo que falla no se ve mirando:
// una medida que sale cero, una clase que no llegó, un estilo que el navegador no aplicó.
const dom = args.includes("--dom");
// Cuantos pixeles de pantalla por pixel de CSS. Existe porque **Chrome tiene un ancho
// minimo de ventana de unos 500 px**: al pedirle --window-size=284 pinta la pagina a 500 y
// recorta la foto a 284, asi que la mitad derecha del menu de bandeja parecia no existir.
// Con --escala=2 y --force-device-scale-factor=2 la ventana fisica pasa de ese minimo y la
// pagina se sigue pintando a 284.
//
// **--window-size va en pixeles de CSS, no fisicos**, asi que NO se multiplica por la
// escala. Multiplicarlo pintaba la pagina al doble de ancho: la foto salia con el doble de
// pixeles, la ventana con el doble de sitio y el contenido en su tamanno de siempre, o sea
// media foto vacia que en la ventana de verdad no existe.
const escala = bandera("escala", null);
// Cuánto tiempo virtual corre antes de la foto. Sube para lo que tarda en aparecer y baja
// para lo que se mueve solo: la cuenta atrás llega a cero en tres segundos de reloj, así
// que con el valor de siempre se fotografía sola el final y nunca un número.
const tiempo = bandera("tiempo", cuenta !== null ? "800" : "4000");

if (!existsSync(join(DIST, "index.html"))) {
  console.error("no hay dist/: corre antes `pnpm build`");
  process.exit(1);
}

// Los atajos de fábrica (`Settings::default` en src-tauri/src/settings.rs): estas fotos salen en
// la web y en el README, y hasta el 15-nov enseñaban Ctrl+Shift+S y Ctrl+Shift+A, que no trae nadie.
const AJUSTES = {
  captureShortcut: "CmdOrCtrl+Shift+Digit2",
  recordShortcut: "CmdOrCtrl+Shift+Digit5",
  replayShortcut: "CmdOrCtrl+Shift+Digit6",
  editShortcut: "Super+Shift+KeyL",
  replayEnabled: anillo,
  replaySeconds: segundosAnillo,
  replayScreen: null,
  replayFps: 15,
  replayMicrophone: false,
  replayHeight: 720,
  saveDirectory: "C:\\Users\\yo\\Pictures\\winshotx",
  copyAfterCapture: true,
  openEditorAfterRecording: true,
  captureCursor: true,
  recordAudio: false,
  recordMicrophone: false,
  highlightClicks: false,
  highlightKeys: false,
  fps: 30,
  playSound: false,
  showMagnifier: true,
  startWithWindows: false,
  captureDelaySeconds: 0,
  hideDesktopIcons: false,
  captureFlow: "toolbar",
  theme: tema,
  language: idioma,
  printScreenCapture: false,
  takeWinShiftS: teclaPendiente,
  // Lo único que decide si sale la bienvenida o los ajustes.
  onboarded: !bienvenida,
  snippingKeyRestore: null,
  disabledHotkeysRestore: null,
  // S2 (grabación): con --camara, la cámara encendida y dos para elegir.
  zoomShortcut: "CmdOrCtrl+Shift+9",
  recordCamera: args.includes("--camara"),
  cameraDevice: null,
  // S40 (tamaño fijo)
  ventanaAjustes: guardada
    ? { ancho: Number(guardada.split(",")[0]), alto: Number(guardada.split(",")[1]) }
    : null,
};

/**
 * Lo que mide un PNG, leído de su cabecera.
 *
 * Los ocho primeros bytes son la firma y los ocho siguientes la cabecera del trozo IHDR;
 * el ancho y el alto son los dos enteros de 32 bits que vienen justo detrás. Se lee a mano
 * para no meter una dependencia solo por esto.
 */
function medidaDelPng(ruta) {
  const bytes = readFileSync(resolve(ruta));
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

const REGION = editor ? medidaDelPng(editor) : { width: 1280, height: 800 };

// S11 (pistas): con --pistas, la sesión trae el sonido del PC y el micrófono por separado, cada
// uno en un WAV que sirve este banco. Son silencio a propósito: el navegador del banco no tiene
// que hacer sonar nada en el escritorio de nadie.
const pistas = args.includes("--pistas");
// Con --pistas-mudas, además, como la grabación del 14-nov: el PC a -56 dB y el micro en ceros,
// para ver el aviso de la pista muda debajo de cada mando.
const pistasMudas = args.includes("--pistas-mudas");

/** Un WAV de silencio de esos segundos, en el formato que graba la app (48 kHz, estéreo, 16 bits). */
function wavDeSilencio(segundos) {
  const datos = Math.round(48_000 * segundos) * 4;
  const wav = Buffer.alloc(44 + datos);
  wav.write("RIFF", 0);
  wav.writeUInt32LE(36 + datos, 4);
  wav.write("WAVEfmt ", 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(2, 22);
  wav.writeUInt32LE(48_000, 24);
  wav.writeUInt32LE(48_000 * 4, 28);
  wav.writeUInt16LE(4, 32);
  wav.writeUInt16LE(16, 34);
  wav.write("data", 36);
  wav.writeUInt32LE(datos, 40);
  return wav;
}

// Una sesión de mentira para el editor: un solo fotograma repetido, que es todo lo que
// hace falta para mirar la pantalla. Sin `mp4Path` la vista previa es la imagen, que es
// justo lo que se quiere fotografiar.
const SESION = {
  id: "vista",
  region: { x: 0, y: 0, ...REGION },
  fps: 30,
  frameCount: CUANTOS,
  durationMs: fija ? 0 : Math.round(duracion * 1000),
  hasAudio: true,
  hasClicks: true,
  cursorBaked: false,
  format: fija ? "still" : "video",
  mp4Path: video ? "C:\\\\sesion\\\\preview.mp4" : null,
  // S11 (pistas)
  ...(pistas ? { sonidoPc: "C:\\sesion\\sonido-pc.wav", microfono: "C:\\sesion\\microfono.wav" } : {}),
  ...(pistas && pistasMudas ? { picoPc: 0.0016, picoMicrofono: 0 } : {}),
};

const FOTOGRAMAS = Array.from({ length: CUANTOS }, (_, i) => ({
  index: i,
  timestampMs: Math.round((i * 1000) / 30),
  durationMs: 33,
  thumbPath: "/editor.png",
}));

const AHORA = Date.now();
const HISTORIAL = Array.from({ length: historialLleno }, (_, i) => ({
  ruta: `C:\\Users\\yo\\Pictures\\winshotx\\winshotx-${i}.png`,
  nombre: `winshotx-${i}.png`,
  tipo: i % 5 === 2 ? "video" : "foto",
  bytes: 120_000 + i * 7_000,
  cuandoMs: AHORA - i * 5_400_000,
}));

const RESPUESTAS = {
  ...(historialLleno ? { historial_lista: { entradas: HISTORIAL, total: HISTORIAL.length, buscable: true, porLeer: 0 } } : {}),
  get_settings: AJUSTES,
  set_settings: AJUSTES,
  shortcut_status: { capture: true, edit: true, record: true, replay: true, printScreen: false, winShiftS: false },
  // El anillo de los últimos segundos, encendido y con tres pantallas: es la única forma
  // de mirar esa sección entera, porque sus filas dependen de lo que conteste Rust.
  replay_status: {
    running: anillo,
    seconds: segundosAnillo,
    screen: 2,
    screenLabel: "\\.\DISPLAY2",
    bytes: 214_000_000,
    bytesPerSecond: 3_400_000,
    width: 1280,
    height: 720,
    bufferedMs: segundosAnillo * 1000,
  },
  list_screens: [
    { id: 0, label: "1", x: 0, y: 0, width: 1920, height: 1080, scale: 1, isPrimary: true },
    { id: 1, label: "2", x: 1920, y: 0, width: 1080, height: 1920, scale: 1, isPrimary: false },
    { id: 2, label: "3", x: -1920, y: 0, width: 1920, height: 1080, scale: 1, isPrimary: false },
  ],
  cache_stats: { bytes: 0, sessions: 0 },
  // S2 (grabación)
  list_cameras: [
    { id: "usb-1", nombre: "HP True Vision FHD Camera" },
    { id: "usb-2", nombre: "Logitech HD Pro Webcam C920" },
  ],
  captura_moderna: !sinModerna,
  otros_grabadores: { nvidia: otros, barraDeJuego: otros },
  print_screen_state: { enabled: false, active: false, takenByWindows: true, storeBuild: tienda },
  is_store_build: tienda,
  just_updated: actualizado,
  tray_menu_state: {
    version: "0.2.6",
    recording: false,
    replay: anillo,
    captureShortcut: "Ctrl+Shift+2",
    recordShortcut: "Ctrl+Shift+5",
    replayShortcut: "Ctrl+Shift+6",
  },
  // S7 (cursor): lo anotado al grabar, para que la vista previa tenga clics, ratón y escritura
  // que dibujar: un clic en el centro a los 3 s, el ratón cruzando, y un rato escribiendo.
  session_studio: {
    clics: [{ ms: 3000, x: 640, y: 400, derecho: false }],
    teclas: [],
    cursor: Array.from({ length: Math.round(duracion * 30) }, (_, i) => [Math.round((i * 1000) / 30), 100 + (i * 7) % 1080, 400]),
    formas: [],
    punteros: [],
    cambiosPuntero: [],
    marcasZoom: [],
    camara: null,
    escritura: [{ desdeMs: 8000, hastaMs: 10000, caret: [300, 200] }],
  },
  session_info: SESION,
  // S8 (cámara en el Estudio): con --camara-estudio, la sesión trae webcam. Su vídeo lo sirve
  // el mismo `/editor.mp4`, que es a donde va cualquier `.mp4` en este banco.
  camara_de_la_sesion: args.includes("--camara-estudio")
    ? { ruta: "C:\\sesion\\camara.mp4", ancho: 1280, alto: 800, desfaseMs: 0, primerMs: 0 }
    : null,
  session_frames: FOTOGRAMAS,
  frame_image: "/editor.png",
  ffmpeg_available: false,
  // Guardar contesta como Rust, y lo que se le pidió queda en window.__llamadas para que
  // una prueba con Playwright compruebe que lo recortado es lo que se manda.
  export_media: { path: "C:\\Users\\yo\\Videos\\winshotx-prueba.mp4", bytes: 2_400_000, copied: false, copyError: null, elapsedMs: 900 },
};

const OVERLAY = {
  monitor: { id: 0, label: "principal", x: 0, y: 0, width: 1280, height: 800, scale: 1, isPrimary: true },
  generation: 1,
  windows: [
    { title: "Documento sin título - Bloc de notas", rect: { x: 90, y: 110, width: 520, height: 340 } },
    { title: "Explorador de archivos", rect: { x: 660, y: 260, width: 540, height: 400 } },
  ],
  settings: AJUSTES,
  intent: grabar ? "record" : "capture",
  // Se finge la pantalla 2 de 3, que es el caso que hay que poder mirar.
  screenNumber: 2,
  screenCount: 3,
};

/**
 * Sin transiciones de CSS.
 *
 * El navegador sin ventana avanza el reloj a saltos (`--virtual-time-budget`) y las
 * transiciones se quedan congeladas a medias: una pestaña recien pulsada sale con el
 * fondo de la anterior, y parece un fallo de la aplicacion que en el DOM no existe.
 * Costo un rato la primera vez. Las animaciones de framer-motion no se tocan: esas van
 * por JavaScript y se resuelven solas.
 */
const SIN_TRANSICIONES = `<style>*,*::before,*::after{transition:none !important}</style>`;

// El idioma y el tema los lee cada ventana de `localStorage` al arrancar, ANTES de
// preguntarle nada a Rust: es lo que evita que las frases cambien delante del usuario en la
// primera pintada. Ponerlo solo en los ajustes de mentira no basta, y por eso el editor
// salia en espannol con --idioma=en sin que nada se quejara: los ajustes son de la ventana
// principal y el editor ni los pide.
const IDIOMA = `<script>
try {
  localStorage.setItem("winshotx.idioma", ${JSON.stringify(idioma === "sistema" ? "sistema" : idioma)});
  localStorage.setItem("winshotx.tema", ${JSON.stringify(tema)});
} catch (e) {}
</` + `script>`;

const MOCK = `<script>
window.__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  convertFileSrc: (p) =>
    String(p).endsWith("sonido-pc.wav")
      ? "/sonido-pc.wav"
      : String(p).endsWith("microfono.wav")
      ? "/microfono.wav"
      : String(p).endsWith(".mp4")
      ? "/editor.mp4"
      : ${anclada !== null}
        ? "/anclada.png"
        : ${editor !== null}
          ? "/editor.png"
          : p,
  transformCallback: (cb) => { const id = Math.floor(Math.random() * 1e9); window["_" + id] = cb; return id; },
};
// El overlay decodifica su pantalla congelada con createImageBitmap, y el Chrome sin ventana
// con reloj virtual no espera a ese decodificador (va en otro hilo): la foto salia con la
// pantalla de arranque. Un <img> con un blob si cuenta como carga y el reloj lo espera, y
// drawImage lo acepta igual que a un bitmap.
window.createImageBitmap = (blob) => new Promise((listo, falla) => {
  const img = new Image();
  img.onload = () => listo(img);
  img.onerror = () => falla(new Error("no se ha podido decodificar el congelado"));
  img.src = URL.createObjectURL(blob);
});
Object.assign(window.__TAURI_INTERNALS__, {
  // Los eventos de Tauri, de mentira pero funcionando: la app los usa para hablar entre
  // sus ventanas, y sin esto un botón que emite un evento no hace absolutamente nada aquí.
  _oyentes: {},
  invoke: function (cmd, args) {
    const tabla = ${JSON.stringify(RESPUESTAS)};
    if (cmd === "overlay_bootstrap") return Promise.resolve(${JSON.stringify(OVERLAY)});
    // La pantalla congelada viaja por el IPC en PNG; aquí la sirve este mismo servidor.
    if (cmd === "freeze_png") return fetch("/freeze.png").then((r) => r.arrayBuffer());
    if (cmd === "historial_miniatura") return Promise.reject("sin miniatura en el banco");
    (window.__llamadas ??= []).push({ cmd, args });
    if (cmd in tabla) return Promise.resolve(tabla[cmd]);
    if (cmd === "plugin:event|listen") {
      (this._oyentes[args.event] ??= []).push(args.handler);
      return Promise.resolve(this._oyentes[args.event].length);
    }
    if (cmd === "plugin:event|emit" || cmd === "plugin:event|emit_to") {
      for (const id of this._oyentes[args.event] ?? []) {
        window["_" + id]?.({ event: args.event, id: 0, payload: args.payload });
      }
      return Promise.resolve(null);
    }
    // S24: la ventana de mentira, para que la página pueda medirse y ponerse su tamaño. Mide lo
    // que mide el navegador sin ventana, con una barra de título de 32 px encima, y está
    // arriba del todo de una pantalla de 1920 de ancho con --zona de alto útil.
    const dpr = devicePixelRatio;
    const fisico = (n) => Math.round(n * dpr);
    if (cmd === "plugin:window|scale_factor") return Promise.resolve(dpr);
    if (cmd === "plugin:window|inner_size") {
      return Promise.resolve({ width: fisico(innerWidth), height: fisico(innerHeight) });
    }
    if (cmd === "plugin:window|outer_size") {
      return Promise.resolve({ width: fisico(innerWidth), height: fisico(innerHeight + 32) });
    }
    if (cmd === "plugin:window|outer_position") return Promise.resolve({ x: 0, y: 0 });
    if (cmd === "plugin:window|current_monitor") {
      const util = { position: { x: 0, y: 0 }, size: { width: fisico(1920), height: fisico(${zona}) } };
      return Promise.resolve({
        name: "banco",
        scaleFactor: dpr,
        position: util.position,
        size: { width: fisico(1920), height: fisico(${zona} + 48) },
        workArea: util,
      });
    }
    if (cmd === "plugin:window|set_size") {
      // Lo que se pide queda en el DOM para la primera pasada, que lo lee con --dump-dom.
      const s = args.value?.size ?? args.value;
      let m = document.querySelector('meta[name="winshotx-medida"]');
      if (!m) {
        m = document.createElement("meta");
        m.name = "winshotx-medida";
        document.head.appendChild(m);
      }
      m.content = [s.width, s.height, s.type ?? "Logical", dpr].join(",");
      return Promise.resolve(null);
    }
    if (cmd.startsWith("plugin:")) return Promise.resolve(null);
    return Promise.resolve(null);
  },
});
// Soltar un oyente al cerrar un componente: la app de verdad lo hace con este objeto de
// Tauri, y sin él la página da un error que en la app no existe.
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
  unregisterListener: (evento, id) => {
    const lista = window.__TAURI_INTERNALS__._oyentes[evento];
    if (lista) lista.splice(id - 1, 1, undefined);
  },
};
</script>`;

// Sin ratón no hay hover, y lo que solo se ve al pasar por encima no sale en la foto.
// Lo que se pinta con `hover:` o `group-hover:` de CSS no lo enciende esto: eso se mira
// levantando la pantalla con `--servir` y mandando un ratón de verdad con Playwright.
//
// Y OJO con el overlay de selección: ahí este ratón de mentira NO llega. Comprobado el 9
// de septiembre de 2026 con `--dom`: la lupa se queda en `left: 18px; top: 18px`, o sea con
// el cursor en 0,0, aunque se mande al centro de la pantalla. No es la lupa, es que el
// componente no recibe el evento. Para probar dónde se coloca la lupa está su prueba de
// Vitest, `SelectionCanvas.test.tsx`, que sí puede mover el ratón.
const RATON = raton
  ? `<script>
addEventListener("load", () => {
  const [x, y] = ${JSON.stringify(raton)}.split(",").map(Number);
  setTimeout(() => {
    const bajo = document.elementFromPoint(x, y);
    // El "entra" va antes del "se mueve" y NO burbujea, igual que en un raton de verdad:
    // se manda a cada antepasado por separado. Sin esto no se ven los controles que solo
    // aparecen al pasar por encima, como los de la captura anclada.
    for (let el = bajo; el; el = el.parentElement) {
      el.dispatchEvent(new PointerEvent("pointerenter", { clientX: x, clientY: y }));
      el.dispatchEvent(new PointerEvent("pointerover", { clientX: x, clientY: y, bubbles: true }));
    }
    bajo?.dispatchEvent(
      new PointerEvent("pointermove", { clientX: x, clientY: y, bubbles: true }),
    );
  }, 600);
});
</script>`
  : "";

// El apartado se elige haciendo clic en su icono del riel, como haría una persona: así se
// fotografía la pantalla de verdad y no un estado montado a mano que quizá no exista. Se
// busca por su `data-vista`, que no cambia con el idioma.
const SECCION = seccion
  ? `<script>
addEventListener("load", () => {
  setTimeout(() => {
    document.querySelector('[data-riel] [data-vista=${JSON.stringify(seccion)}]')?.click();
  }, 500);
});
</script>`
  : "";

// Avanzar se hace pulsando el botón de la esquina, como una persona: es el último del
// pie, y así el guion no depende de cómo se llame en cada paso.
const PASO = paso
  ? `<script>
addEventListener("load", () => {
  let n = ${JSON.stringify(Number(paso))};
  const avanzar = () => {
    if (n-- <= 0) return;
    const botones = document.querySelectorAll("footer button");
    botones[botones.length - 1]?.click();
    setTimeout(avanzar, 320);
  };
  setTimeout(avanzar, 500);
});
</script>`
  : "";

const TOUR = tour !== null
  ? `<script>
addEventListener("load", () => {
  setTimeout(() => {
    // Por su data-vista y su data-fila, no por el texto: los rótulos cambian con el
    // idioma. El tour se empieza desde su fila de «Ayuda y winshotx».
    document.querySelector('[data-riel] [data-vista="ayuda"]')?.click();
    setTimeout(() => {
      // El último botón de la fila: el primero es el icono, que abre la explicación larga.
      [...document.querySelectorAll('[data-fila="appTour"] button')].pop()?.click();
      let n = ${JSON.stringify(Number(tour))};
      const avanzar = () => {
        if (n-- <= 0) return;
        dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
        setTimeout(avanzar, 260);
      };
      setTimeout(avanzar, 420);
    }, 420);
  }, 500);
});
</script>`
  : "";

const TECLA = tecla
  ? `<script>
addEventListener("load", () => {
  setTimeout(() => dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(tecla)}, bubbles: true })), 650);
});
</script>`
  : "";

// Arrastrar de verdad: sin soltar el ratón no hay recorte, y sin recorte no salen ni la
// barra de la selección ni las asas ni la medida.
const SELECCION = seleccion
  ? `<script>
addEventListener("load", () => {
  const [x, y, w, h] = ${JSON.stringify(seleccion)}.split(",").map(Number);
  const nuevo = (tipo, cx, cy) => new PointerEvent(tipo, { clientX: cx, clientY: cy, bubbles: true });
  setTimeout(() => {
    (document.querySelector("[class*=h-screen]") ?? document.body).dispatchEvent(nuevo("pointerdown", x, y));
    setTimeout(() => {
      dispatchEvent(nuevo("pointermove", x + w, y + h));
      setTimeout(() => dispatchEvent(nuevo("pointerup", x + w, y + h)), 60);
    }, 60);
  }, 700);
});
</script>`
  : "";

// El recorte del editor se coloca como lo haría una persona: se pulsa el botón y se
// arrastra sobre la vista previa. Así se fotografía el estado de verdad y no uno montado
// a mano que quizá el editor nunca llegue a tener.
const RECORTE = recorte
  ? `<script>
addEventListener("load", () => {
  const [x, y, w, h] = ${JSON.stringify(recorte)}.split(",").map(Number);
  const nuevo = (tipo, cx, cy) => new PointerEvent(tipo, { clientX: cx, clientY: cy, bubbles: true });
  setTimeout(() => {
    [...document.querySelectorAll("button")]
      .find((b) => (b.getAttribute("title") ?? "").startsWith("Recortar"))
      ?.click();
    setTimeout(() => {
      const capa = document.querySelector('svg[role="figure"]');
      capa?.dispatchEvent(nuevo("pointerdown", x, y));
      setTimeout(() => {
        capa?.dispatchEvent(nuevo("pointermove", x + w, y + h));
        setTimeout(() => capa?.dispatchEvent(nuevo("pointerup", x + w, y + h)), 60);
      }, 60);
    }, 120);
  }, 700);
});
</script>`
  : "";

const TIPOS = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
};

const server = createServer(async (req, res) => {
  const ruta = req.url.split("?")[0];
  // El overlay pide su pantalla congelada por el protocolo asset, que aquí es este servidor.
  if (ruta === "/freeze.png" && overlay) {
    res.writeHead(200, { "Content-Type": "image/png" });
    res.end(await readFile(resolve(overlay)));
    return;
  }
  // Y la ventana anclada pide su imagen por el mismo camino.
  if (ruta === "/anclada.png" && anclada) {
    res.writeHead(200, { "Content-Type": "image/png" });
    res.end(await readFile(resolve(anclada)));
    return;
  }
  // El editor pide sus miniaturas y su fotograma grande, todos el mismo archivo.
  if (ruta === "/editor.mp4" && video) {
    const datos = await readFile(resolve(video));
    // Por trozos, como el protocolo de Tauri: sin `Range` el navegador no puede saltar a
    // mitad del vídeo, y mover el cabezal o un corte lo deja clavado en el segundo cero.
    // Parecía un fallo del editor y era del banco.
    const rango = /bytes=(\d*)-(\d*)/.exec(req.headers.range ?? "");
    if (rango) {
      const inicio = rango[1] ? Number(rango[1]) : 0;
      const fin = rango[2] ? Math.min(Number(rango[2]), datos.length - 1) : datos.length - 1;
      res.writeHead(206, {
        "content-type": "video/mp4",
        "content-length": fin - inicio + 1,
        "content-range": `bytes ${inicio}-${fin}/${datos.length}`,
        "accept-ranges": "bytes",
      });
      res.end(datos.subarray(inicio, fin + 1));
      return;
    }
    res.writeHead(200, {
      "content-type": "video/mp4",
      "content-length": datos.length,
      "accept-ranges": "bytes",
    });
    res.end(datos);
    return;
  }
  // S11 (pistas): los dos WAV de la sesión, por trozos como el protocolo de Tauri.
  if ((ruta === "/sonido-pc.wav" || ruta === "/microfono.wav") && pistas) {
    const datos = wavDeSilencio(duracion);
    const rango = /bytes=(\d*)-(\d*)/.exec(req.headers.range ?? "");
    const inicio = rango?.[1] ? Number(rango[1]) : 0;
    const fin = rango?.[2] ? Math.min(Number(rango[2]), datos.length - 1) : datos.length - 1;
    res.writeHead(rango ? 206 : 200, {
      "content-type": "audio/wav",
      "content-length": fin - inicio + 1,
      "accept-ranges": "bytes",
      ...(rango ? { "content-range": `bytes ${inicio}-${fin}/${datos.length}` } : {}),
    });
    res.end(datos.subarray(inicio, fin + 1));
    return;
  }
  if (ruta === "/editor.png" && editor) {
    res.writeHead(200, { "Content-Type": "image/png" });
    res.end(await readFile(resolve(editor)));
    return;
  }
  const archivo = join(DIST, ruta === "/" ? "index.html" : ruta);
  try {
    let cuerpo = await readFile(archivo);
    if (extname(archivo) === ".html") cuerpo = String(cuerpo).replace("<head>", "<head>" + IDIOMA + SIN_TRANSICIONES + MOCK + RATON + SELECCION + RECORTE + TECLA + SECCION + PASO + TOUR);
    res.writeHead(200, { "Content-Type": TIPOS[extname(archivo)] ?? "application/octet-stream" });
    res.end(cuerpo);
  } catch {
    res.writeHead(404).end("no está");
  }
});

const NAVEGADORES = [
  "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
];
const navegador = NAVEGADORES.find(existsSync);
if (!navegador) {
  console.error("no encuentro Brave, Chrome ni Edge");
  process.exit(1);
}

server.listen(0, async () => {
  let pagina = overlay ? "overlay.html" : "index.html";
  // La cuenta atrás es una ventanita cuadrada de 132 px, pero el navegador sin ventana no
  // baja de unos 500: por debajo de eso deja el lienzo a 500 igual y la foto sale recortada
  // por la esquina, en negro, porque lo centrado se queda fuera. Así que se fotografía a
  // 500 y sale con más aire del que tiene de verdad. Para verla a su tamaño real hace
  // falta un navegador de verdad con el viewport a 132.
  // La principal nace a 723 de alto, como en `tauri.conf.json`.
  let [w, h] = [ancho, altoForzado ?? (pagina === "index.html" ? "723" : alto)];
  if (cuenta !== null) {
    pagina = `cuenta.html?segundos=${cuenta}`;
    [w, h] = ["500", "500"];
  }
  if (anclada !== null) {
    // La ventana anclada sale del tamaño del recorte, así que aquí manda --ancho/--alto.
    pagina = `pin.html?imagen=${encodeURIComponent(resolve(anclada))}`;
  }
  if (barraScroll) {
    pagina = "overlay.html?barra=scroll";
    [w, h] = ["500", "52"];
  }
  if (menu) {
    pagina = "tray-menu.html";
  } else if (editor !== null) {
    pagina = "editor.html?session=vista";
  }
  const url = `http://127.0.0.1:${server.address().port}/${pagina}`;
  // `--servir` no fotografía: deja la pantalla montada y en pie para que la mire otro.
  if (servir) {
    console.log(url);
    return;
  }
  const lanzar = (alto, volcar, mirar) =>
    spawn(navegador, [
      "--headless=new",
      "--disable-gpu",
      "--hide-scrollbars",
      `--window-size=${w},${alto}`,
      ...(escala ? [`--force-device-scale-factor=${escala}`] : []),
      ...(volcar ? ["--dump-dom"] : [`--screenshot=${salida}`]),
      // Sin esto sale la pantalla antes de que React pinte nada.
      `--virtual-time-budget=${tiempo}`,
      // Y así se fotografía lo que ve quien tiene puesto "reducir movimiento" en Windows,
      // que es como la app se comporta desde que respeta esa preferencia.
      "--force-prefers-reduced-motion",
      url,
    ], { stdio: mirar ? ["ignore", "pipe", "ignore"] : volcar ? "inherit" : undefined });
  const fotografiar = (alto) => {
    const hijo = lanzar(alto, dom, false);
    hijo.on("exit", (code) => {
      server.close();
      if (!dom) console.log(code === 0 ? `hecha: ${salida} (${w} x ${alto})` : `el navegador salió con ${code}`);
      process.exit(code ?? 1);
    });
  };
  // Los ajustes y la bienvenida, sin --alto: primero se deja que la página pida su alto,
  // como en la app.
  const ajustes = pagina === "index.html" && altoForzado === null;
  if (!ajustes) {
    fotografiar(h);
    return;
  }
  // La primera pasada va con Playwright y reloj de verdad, no con el reloj virtual: el
  // ResizeObserver que hace que la ventana se ajuste al cambiar de pestaña solo avisa cuando
  // el navegador pinta, y con el reloj virtual la foto llegaba antes del siguiente pintado.
  // La mitad de las veces La app salía con el alto de Capturar (comprobado el 14-nov-2026).
  const { chromium } = await import("playwright");
  const edge = await chromium.launch({ channel: "msedge", headless: true });
  const contexto = await edge.newContext({
    viewport: { width: Number(w), height: Number(h) },
    deviceScaleFactor: Number(escala ?? 1),
    reducedMotion: "reduce",
  });
  const p = await contexto.newPage();
  await p.goto(url);
  // Lo que tarda en hacer su recorrido el guion de la sección o del tour, y después se
  // espera a que el alto pedido deje de cambiar.
  await p.waitForTimeout(
    1200 +
      (tour !== null ? 900 + 300 * Number(tour) : 0) +
      (paso !== null ? 400 + 320 * Number(paso) : 0),
  );
  const leer = () =>
    p.evaluate(() => document.querySelector('meta[name="winshotx-medida"]')?.content ?? null);
  let pedida = await leer();
  for (let i = 0; i < 10; i++) {
    await p.waitForTimeout(300);
    const otra = await leer();
    if (otra === pedida) break;
    pedida = otra;
  }
  // La bienvenida se fotografía aquí mismo, con este reloj de verdad. Con el reloj virtual de
  // la pasada de abajo, `--paso=N` sacaba siempre el paso 1: el cambio de paso espera a que
  // acabe la salida del anterior (`AnimatePresence mode="wait"`), y esa salida no acababa.
  if (bienvenida && !dom) {
    let altoFoto = Number(h);
    if (pedida) {
      const [, altoPaso, tipoPaso, dprPaso] = pedida.split(",");
      const cssPaso = tipoPaso === "Physical" ? Number(altoPaso) / Number(dprPaso) : Number(altoPaso);
      altoFoto = Math.ceil(cssPaso - 0.01);
    }
    await p.setViewportSize({ width: Number(w), height: altoFoto });
    await p.waitForTimeout(400);
    await p.screenshot({ path: salida });
    await edge.close();
    server.close();
    console.log(`hecha: ${salida} (${w} x ${altoFoto})`);
    process.exit(0);
  }
  await edge.close();
  if (!pedida) {
    console.log(`la página no pidió alto: foto a ${h}`);
    fotografiar(h);
    return;
  }
  const [, altoPedido, tipo, dpr] = pedida.split(",");
  const css = tipo === "Physical" ? Number(altoPedido) / Number(dpr) : Number(altoPedido);
  fotografiar(String(Math.ceil(css - 0.01)));
});
