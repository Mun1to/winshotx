/** Contrato compartido con Rust. Todo en pixeles FISICOS del escritorio virtual. */

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface MonitorInfo {
  id: number;
  label: string;
  /** Origen del monitor dentro del escritorio virtual, en pixeles fisicos. */
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  isPrimary: boolean;
}

export interface WindowRect {
  title: string;
  rect: Rect;
  /** El identificador de la ventana en Windows, para poder grabarla a ella. */
  hwnd: number;
}

/** Que pasa al soltar el raton sobre la region. Son los dos perfiles de trabajo. */
export type CaptureFlow = "toolbar" | "instant";

/** De que color se pinta la app. "sistema" es seguir a Windows y cambiar con el. */
export type Theme = "sistema" | "claro" | "oscuro";

/** En que idioma habla la app. "sistema" es el de Windows, si winshotx lo habla. */
export type Language = "sistema" | "es" | "en" | "zh" | "ru";

/**
 * Con que se abrio el overlay: el mismo sirve para capturar, para grabar y para capturar
 * llevando la foto derecha al editor.
 */
export type OverlayIntent = "capture" | "record" | "edit";

/** Que se hara con el recorte. Se elige en la barra de arriba, antes de recortar. */
export type CaptureMode = "still" | "video" | "gif";

export interface OverlayPayload {
  monitor: MonitorInfo;
  /**
   * Todas las pantallas de esta captura, la propia incluida, en pixeles fisicos del
   * escritorio virtual: con ellas el recorte puede empezar en una y seguir en la de al lado
   * (`lib/seleccionCompartida.ts`). Un payload viejo no la trae, y entonces el overlay se
   * porta como con una sola pantalla, sin cruzar.
   */
  monitores?: MonitorInfo[];
  /**
   * De que disparo del atajo es este payload. Se devuelve en `overlayListo` al tener la
   * imagen pintada, para que un aviso tardio de una captura ya cancelada no ensenne nada.
   */
  generation: number;
  windows: WindowRect[];
  settings: Settings;
  intent: OverlayIntent;
  /** Que numero de pantalla es esta, empezando por 1. */
  screenNumber: number;
  /** Cuantas pantallas hay en total. Con una sola no hace falta numerarlas. */
  screenCount: number;
  /**
   * La ultima region capturada, en coordenadas del escritorio virtual, o `null` si
   * todavia no se ha capturado nada desde que arranco la app. Viene en coordenadas
   * globales porque puede ser de otro monitor: cada overlay mira si es suya.
   */
  lastRegion: Rect | null;
  /**
   * Si hay una grabación en marcha: entonces el overlay solo hace fotos, y la barra no
   * ofrece Vídeo ni GIF (otra grabación daría «ya hay una grabación en curso»).
   */
  recording?: boolean;
  /**
   * Con qué se para una grabación. Solo llega en Linux, donde puede no haber barra de
   * grabar: la pantalla de elegir zona lo dice antes de empezar (`lib/comoParar.ts`).
   */
  comoParar?: ComoParar;
}

/** Con qué cuenta esta persona para parar una grabación en Linux. */
export interface ComoParar {
  /** La tecla de grabar, que también para, escrita para leerla. `null` si no hay ninguna. */
  atajo: string | null;
  /** Este escritorio enseña la bandeja (el GNOME de fábrica no). */
  bandeja: boolean;
  /** El escritorio tiene su propio botón de dejar de compartir la pantalla (GNOME, KDE). */
  escritorio: boolean;
  /** Lo que se escribe en una consola para parar («winshotx --record»). */
  orden: string;
  /**
   * La tecla que para una captura con scroll antes de que llegue al final («Esc» en X11, la
   * de capturar en Wayland). Se dice antes de empezar porque en Linux puede no haber barra:
   * no se puede sacar de las fotos. `null` si no hay ninguna (Wayland sin tecla puesta).
   */
  scroll?: string | null;
  /** Lo que se escribe en una consola para pararla («winshotx --capture»). */
  scrollOrden?: string;
  /**
   * Al empezar, el escritorio va a preguntar si deja mover el puntero (Wayland sin permiso
   * guardado). Se avisa antes: en esa pregunta viene apagado, y sin él no baja sola.
   */
  scrollPregunta?: boolean;
}

export type StillAction = "copy" | "save" | "save_as" | "edit" | "pin" | "text" | /* S4 (capturas) */ "qr";

export interface StillResult {
  path: string | null;
  copied: boolean;
  width: number;
  height: number;
}

export type RecordFormat = "gif" | "video";

/** Lo que puede traer una sesion: una grabacion o una captura fija llevada al editor. */
export type SessionFormat = RecordFormat | "still";

export interface RecordOptions {
  format: RecordFormat;
  fps: number;
  audio: boolean;
  /** La voz por el micrófono. Con el audio del sistema puesto, cada uno va a su pista. */
  microphone: boolean;
  /** Marcar cada clic con un aro dentro del vídeo. */
  highlightClicks: boolean;
  /** Enseñar los atajos que se pulsan. Solo atajos, nunca una tecla suelta. */
  highlightKeys: boolean;
  /**
   * La ventana que se graba, cuando se graba UNA ventana y no un trozo de pantalla.
   *
   * Con esto puesto, lo que pase por delante no sale en el vídeo: Windows compone cada
   * ventana por su cuenta y se le pide esa. Sin esto, se graba la región, que es lo de
   * siempre y lo que vale para grabar varias cosas a la vez.
   */
  window?: number;
}

export interface SessionInfo {
  id: string;
  region: Rect;
  fps: number;
  frameCount: number;
  durationMs: number;
  hasAudio: boolean;
  /** Si se pulsó algo mientras se grababa. Sin clics no hay zoom que ofrecer. */
  hasClicks: boolean;
  /** Si el cursor de Windows quedó dentro de los fotogramas. */
  cursorBaked: boolean;
  format: SessionFormat;
  /** MP4 escrito en streaming durante la grabacion, si lo hubo. */
  mp4Path: string | null;
  // S11 (pistas)
  /** El WAV con el sonido del PC, si la grabación lo trae aparte de la voz. */
  sonidoPc?: string | null;
  /** Y el del micrófono. Sin ninguno de los dos, todo suena junto por el vídeo, como antes. */
  microfono?: string | null;
  /** Lo más alto que sonó cada pista al grabarla, de 0 a 1 (0 es silencio exacto). Las
   * sesiones de antes de la 0.4.6 no lo traen. */
  picoPc?: number | null;
  picoMicrofono?: number | null;
  /** Cuántos decibelios se subió el sonido del PC al grabar porque llegó casi mudo. */
  subidaPc?: number | null;
  /** La vista previa se intentó escribir y no salió: no hay que seguir esperándola. */
  previaFallida?: boolean;
  /** La paró la app porque el disco se estaba llenando, no quien grababa. */
  paradaPorDisco?: boolean;
}

/**
 * El aviso de que la vista previa de una sesión ha dejado de estar en camino.
 *
 * Lo rescatado de «los últimos segundos» abre el editor sin vídeo y se escribe por detrás,
 * así que el play tarda unos segundos en encenderse. `listo` viene dentro a propósito: sin
 * él, un fallo al escribirlo dejaría el botón apagado para siempre y sin decir por qué.
 */
export interface AvisoVistaPrevia {
  sessionId: string;
  /** Lo que lleva escrito, de 0 a 100. La espera son unos diez segundos. */
  porCiento: number;
  /** Ya se puede reproducir. */
  listo: boolean;
  /** Y esto, que ya no va a venir. */
  fallida: boolean;
}

/** Un clic anotado al grabar, en píxeles de la región grabada. */
export interface ClicGrabado {
  ms: number;
  x: number;
  y: number;
  derecho: boolean;
}

/** Un atajo anotado al grabar, con su texto ya escrito («Ctrl + C»). */
export interface AtajoGrabado {
  texto: string;
  ms: number;
  x: number;
  y: number;
}

/**
 * Lo que se anotó al grabar y de lo que sale el estudio. La vista previa del editor lo
 * dibuja en vivo encima del vídeo para que se vea antes de exportar.
 */
export interface StudioData {
  clics: ClicGrabado[];
  teclas: AtajoGrabado[];
  /** `[ms, x, y]` por fotograma. */
  cursor: [number, number, number][];
  /** `[ms, forma]` cada vez que el puntero cambió de forma: 0 flecha, 1 texto, 2 mano. */
  formas: [number, number][];
  /** Las imágenes de verdad de los punteros que hubo puestos, leídas de Windows al grabar. */
  punteros: PunteroGrabado[];
  /** `[ms, id]` cada vez que cambió el puntero puesto. `4294967295` es uno que no se pudo leer. */
  cambiosPuntero: [number, number][];
  /** Donde se pulsó la tecla de zoom al grabar: cada una sale como un zoom en la pista. */
  marcasZoom: MarcaZoom[];
  /** La webcam, si se grabó. */
  camara: CamaraGrabada | null;
  /** Los ratos en los que se escribió, sin ninguna tecla dentro. */
  escritura: TramoEscritura[];
}

/** Un puntero leído de Windows durante la grabación, guardado como PNG con transparencia. */
export interface PunteroGrabado {
  id: number;
  ancho: number;
  alto: number;
  /** El punto caliente, en píxeles de la propia imagen. */
  caliente: [number, number];
  archivo: string;
}

/**
 * Dónde mira la cámara del zoom en un fotograma, como trozo de la imagen entera de 0 a 1.
 * Sale de la misma cámara que usa la exportación.
 */
export interface MuestraCamara {
  ms: number;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface FrameMeta {
  index: number;
  timestampMs: number;
  durationMs: number;
  /** Ruta absoluta de la miniatura; el frontend la pasa por convertFileSrc. */
  thumbPath: string;
}

/**
 * Lo que la barra de grabación enseña, cinco veces por segundo.
 *
 * Lleva también lo que no cambia (formato, sonido) para que la barra no tenga que pedir
 * nada al abrirse: el primer tick ya lo trae todo.
 */
export interface RecordingTick {
  elapsedMs: number;
  frames: number;
  bytes: number;
  paused: boolean;
  /** Ya se ha parado y se están haciendo las miniaturas. Es el último tick que llega. */
  saving: boolean;
  format: RecordFormat;
  /** Si el sonido del sistema está entrando de verdad, no si se pidió. */
  audio: boolean;
  microphone: boolean;
  /** Cuánto más se puede grabar antes de que falte disco. Sin dato, hay de sobra. */
  discoQuedaMs?: number | null;
}

export type ExportFormat = "gif" | "mp4" | "png" | "jpg";
export type ExportEngine = "native" | "ffmpeg";

/** Lo de siempre, más lo nuevo del plan (`Edicion`, en `contrato.ts`), todo opcional. */
export interface ExportRequest extends Edicion {
  sessionId: string;
  format: ExportFormat;
  engine: ExportEngine;
  /** Rango de frames incluido, ambos extremos. */
  from: number;
  to: number;
  /**
   * El tramo de la línea de tiempo, en milisegundos de la grabación: manda sobre
   * `from` y `to`, porque un corte a mitad de una pantalla quieta solo cabe en
   * milisegundos. null en una foto, que es un fotograma y no un tramo.
   */
  desdeMs?: number | null;
  hastaMs?: number | null;
  width: number;
  height: number;
  fps: number;
  /** 0..100; en GIF controla dithering y colores, en MP4 el bitrate. */
  quality: number;
  /** Límite del MP4 completo, en MB decimales. Sin él se usa la calidad manual. */
  limiteMb?: number;
  audio: boolean;
  loop: boolean;
  /** Píxeles de aire alrededor de la captura. 0 es sin marco. */
  margin: number;
  /** El fondo de ese aire: blanco, negro, gris, atardecer o menta. */
  background: Background;
  /** Si la captura lleva sombra sobre el fondo. */
  shadow: boolean;
  /** Las marcas dibujadas encima, en coordenadas de 0 a 1. */
  annotations: Anotacion[];
  /** El trozo que se queda, de 0 a 1. null = la captura entera. */
  crop: Recorte | null;
  /** El archivo exacto elegido en «Guardar en…». Manda sobre `destination`. */
  file?: string | null;
  /** Cuánto se acerca la cámara a cada clic. 1 es no acercarse. */
  zoom: number;
  /** Un aro donde se pulsó. */
  clicks: boolean;
  /** La pastilla de abajo con el atajo que se acaba de pulsar. */
  keys: boolean;
  /** Alto del puntero dibujado, en píxeles. 0 deja el que capturó Windows. */
  cursor: number;
  /** A qué velocidad se reproduce lo exportado. 1 es la de verdad. */
  speed: number;
  /** Quitarle al puntero dibujado los temblores de la mano. */
  smoothCursor?: boolean;
  /** Apagar el puntero dibujado cuando lleva un rato quieto. */
  hideIdleCursor?: boolean;
  /** El radio de las esquinas de la captura sobre su fondo, en píxeles. */
  corners?: number;
  /** El volumen del sonido: 1 como se grabó, 0 mudo, 2 el doble. */
  volume?: number;
  /** A qué velocidad se acerca el zoom: 1 la de siempre, 2 el doble de rápido. */
  zoomSpeed?: number;
  /** null = carpeta por defecto de los ajustes. */
  destination: string | null;
  copyToClipboard: boolean;
}

import type { Anotacion } from "./anotaciones";
import type { Recorte } from "./recorte";
import type { CamaraGrabada, Edicion, FondoElegido, MarcaZoom, TramoEscritura } from "./contrato";

/** Los fondos del marco. Unos pocos elegidos, no una rueda de color entera. */
export type Background =
  | "blanco"
  | "negro"
  | "gris"
  | "atardecer"
  | "menta"
  | "noche"
  | "oceano"
  | "coral";

export interface ExportResult {
  path: string;
  bytes: number;
  copied: boolean;
  /** Por qué no se pudo copiar, si se pidió copiar y no salió. */
  copyError: string | null;
  elapsedMs: number;
}

export interface ExportProgress {
  stage: "reading" | "palette" | "encoding" | "compressing" | "writing" | "done";
  done: number;
  total: number;
  /** De qué sesión es: con dos editores abiertos, cada uno atiende solo al suyo. */
  sessionId?: string;
}

export interface Settings {
  captureShortcut: string;
  /** Claro, oscuro, o lo que diga Windows. */
  theme: Theme;
  /** Uno de los que habla winshotx, o el idioma de Windows. */
  language: Language;
  recordShortcut: string;
  /** La tecla que se queda con lo que ACABA de pasar. */
  replayShortcut: string;
  /** La tecla que captura y abre el editor de una vez, sin pasar por la barra. */
  editShortcut: string;
  saveDirectory: string;
  copyAfterCapture: boolean;
  openEditorAfterRecording: boolean;
  captureCursor: boolean;
  recordAudio: boolean;
  /** Grabar también la voz por el micrófono. */
  recordMicrophone: boolean;
  /** Marcar cada clic con un aro dentro del vídeo. */
  highlightClicks: boolean;
  /** Enseñar los atajos que se pulsan. Solo atajos, nunca una tecla suelta. */
  highlightKeys: boolean;
  fps: number;
  /** Grabar siempre la pantalla en un anillo, para poder quedarse con lo último. */
  replayEnabled: boolean;
  /** Cuántos segundos guarda ese anillo hacia atrás. */
  replaySeconds: number;
  /** Qué pantalla vigila, por su número empezando en cero. null = la del ratón. */
  replayScreen: number | null;
  /** A cuántos fotogramas por segundo graba el anillo. */
  replayFps: number;
  /** A qué alto guarda lo grabado. 0 es el de la pantalla, tal cual. */
  replayHeight: number;
  /** Si el anillo abre el micrófono. Aparte del de grabar: el de una webcam la despierta. */
  replayMicrophone: boolean;
  playSound: boolean;
  showMagnifier: boolean;
  startWithWindows: boolean;
  /**
   * Quitar el icono de la bandeja (issue #35). Solo en Windows. Se vuelve abriendo winshotx
   * otra vez, que enseña los ajustes. Rust siempre lo manda; sin él, el icono se ve.
   */
  hideTrayIcon?: boolean;
  /** Segundos de espera antes de congelar la pantalla. 0 es sin espera. */
  captureDelaySeconds: number;
  /** Esconder los iconos del escritorio mientras se congela, y devolverlos después. */
  hideDesktopIcons: boolean;
  captureFlow: CaptureFlow;
  printScreenCapture: boolean;
  takeWinShiftS: boolean;
  onboarded: boolean;
  /** Interno: lo que valía el ajuste de Windows antes de quitarle la tecla. */
  snippingKeyRestore: number | null;
  /** Interno: y las letras que el shell tenía apagadas antes de tocar nada. */
  disabledHotkeysRestore: string | null;
  // Los ajustes nuevos del plan de CleanShot X y Screen Studio, debajo de su marca.
  // S2 (grabación)
  /** La tecla que, mientras grabas, deja una marca de zoom donde está el ratón. */
  zoomShortcut: string;
  /** Grabar también la webcam, aparte, en la carpeta de la sesión. */
  recordCamera: boolean;
  /** Qué cámara, por el identificador que le da Windows. null = la primera que haya. */
  cameraDevice: string | null;
  // S3 (fondos)
  // S4 (capturas)
  /**
   * El fondo de las capturas sueltas al copiarlas o guardarlas. `aire` es el tanto por
   * ciento del lado corto (0 = sin fondo) y `fondo`, uno de los del Estudio. Opcional
   * aquí porque Rust siempre lo manda y unos ajustes viejos no lo traen.
   */
  // S25 (marco): `carcasa` es la ventana o el portátil alrededor de cada captura.
  marcoCapturas?: { aire: number; fondo: Background; elegido?: FondoElegido | null; carcasa?: "ventana" | "portatil" | null };
  /** La miniatura de la esquina después de capturar una foto. */
  miniatura?: boolean;
  /** Cuántos segundos se queda la miniatura. 0 es hasta cerrarla. */
  miniaturaSegundos?: number;
  // S7 (cursor)
  // S8 (cámara en el Estudio)
  // S9 (presets y tapar)
  /** Los estilos guardados con nombre. Solo los cambia `presetsGuardar`. Lo lee `presets.ts`. */
  presets?: import("./ipc").PresetGuardado[];
  // S10 (sonidos)
  /** La marimba al empezar a grabar. Rust siempre lo manda; sin él, encendido. */
  sonidoAlEmpezar?: boolean;
  // S40 (tamaño fijo)
  /**
   * El tamaño de la ventana de ajustes si se ha estirado a mano, en px lógicos; null es el de
   * serie. Solo lo cambia `guardarVentanaAjustes`: `setSettings` deja el que haya.
   */
  ventanaAjustes?: { ancho: number; alto: number } | null;
}

export interface ShortcutStatus {
  capture: boolean;
  /** La que captura y abre el editor. Lleva la tecla Windows, así que puede no darse. */
  edit: boolean;
  record: boolean;
  /** La de los últimos segundos. Solo se pide mientras el anillo está encendido. */
  replay: boolean;
  printScreen: boolean;
  /** Si el escritorio ha soltado ya Win+Mayús+S. Se puede pedir y no conseguir. */
  winShiftS: boolean;
}

/** Dónde corre winshotx (el comando `plataforma`). */
export interface Plataforma {
  sistema: "windows" | "linux" | "macos";
  /** En Wayland las teclas no las pone winshotx: las elige la persona en el escritorio. */
  wayland: boolean;
  /**
   * S45: el escritorio ya toca su obturador cada vez que saca la foto de una captura (GNOME en
   * Wayland, por el portal), y winshotx no puede callarlo: el nuestro no suena encima.
   */
  obturadorDelEscritorio?: boolean;
}

/**
 * Qué sonido se puede grabar en este sistema (el comando `sonido_disponible`). Solo existe en
 * Linux, donde el sonido llega por PipeWire o, donde PipeWire no lo lleva (Ubuntu 22.04, Linux
 * Mint 21), por PulseAudio. Si no hay de ninguno se graba sin sonido, y los ajustes lo dicen.
 */
export interface SonidoDisponible {
  /** Hay una salida de sonido: se puede grabar lo que suena. */
  altavoz: boolean;
  /** Hay una entrada: se puede grabar el micrófono. */
  microfono: boolean;
  /** El sonido lo lleva PulseAudio pero falta el plugin de GStreamer que lo graba. */
  faltaElDePulse?: boolean;
}

/**
 * Lo que le falta a este equipo para guardar un MP4 (el comando `falta_para_el_mp4`). Solo pasa
 * en Linux, donde el MP4 lo escribe el GStreamer del sistema y winshotx no lleva codificador.
 */
export interface FaltaParaElMp4 {
  /** `video`: no hay codificador de H.264 y el MP4 no sale. `sonido`: no hay de AAC y sale mudo. */
  que: "video" | "sonido";
  /** La orden que lo instala, donde se sabe cuál es. */
  orden: string | null;
  /**
   * Es un AppImage cuyo GStreamer no carga los plugins del sistema: instalar el codificador no lo
   * arregla, y lo que se dice es que se use el paquete .deb o .rpm.
   */
  appimage?: boolean;
}

/** Una tecla que ha puesto el escritorio en Wayland. */
export interface TeclaDelEscritorio {
  /** Tal cual la escribe el escritorio («Press <Shift><Control>2» en GNOME). */
  texto: string;
  /** La misma con el formato de los ajustes, o null si no se ha sabido leer. */
  atajo: string | null;
}

/** Lo que el escritorio ha puesto en los atajos que se le piden en Wayland. */
export interface TeclasDelEscritorio {
  capture: TeclaDelEscritorio | null;
  edit: TeclaDelEscritorio | null;
  /** La de grabar, que es también la de parar: en Wayland no hay barra de grabar. */
  record?: TeclaDelEscritorio | null;
  /** S45: la que se queda con los últimos segundos. Solo se pide con el anillo encendido. */
  replay?: TeclaDelEscritorio | null;
  /**
   * Que este escritorio no deja pedirle atajos (Sway y los demás de wlroots): la tecla se pone
   * a mano en su configuración, con `orden` y `--capture` o `--edit`.
   */
  aMano: boolean;
  /** Cómo se escribe winshotx ahí: `winshotx`, o la ruta del AppImage. */
  orden: string;
}

/** Una pantalla del sistema, para poder elegir cuál se vigila. */
export interface Screen {
  id: number;
  label: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  isPrimary: boolean;
}

/** Cómo va el anillo de los últimos segundos. */
export interface ReplayStatus {
  running: boolean;
  seconds: number;
  /** Qué pantalla vigila, empezando por 1, y cómo se llama. */
  screen: number;
  screenLabel: string;
  /** Lo que ocupa ahora mismo en disco. */
  bytes: number;
  /** Y lo que le escribe al disco por segundo, que es lo que cuesta tenerlo puesto. */
  bytesPerSecond: number;
  /** A qué tamaño está grabando, con la calidad ya aplicada. */
  width: number;
  height: number;
  /**
   * Cuánto lleva grabado. Hasta que no llega a la ventana entera, lo que se guarde durará
   * menos de lo que pone el ajuste, y quien lo pulse tiene derecho a saberlo antes.
   */
  bufferedMs: number;
  /**
   * S45 (Linux): por qué está apagado, si no lo apagó la persona (al arrancar sin permiso
   * guardado, o porque el escritorio dejó de compartir la pantalla). En Windows no llega nunca.
   */
  apagadoPor?: "sin-permiso" | "cortado" | "fallo";
  /**
   * Issue #28: si guarda (o guardaría, encendido) en vídeo H.264 con la tarjeta gráfica en vez
   * de fotograma a fotograma. Decide el «hasta X en disco»: de 3,9 GB a 104 MB con lo mismo.
   * Falta en lo que no lo manda (versiones viejas, pruebas): entonces es lo de siempre.
   */
  enVideo?: boolean;
}

export interface PrintScreenState {
  /** winshotx ha pedido la tecla. */
  enabled: boolean;
  /** Y Windows se la ha dado de verdad. */
  active: boolean;
  /** La Herramienta de Recortes la sigue teniendo asignada. */
  takenByWindows: boolean;
  /**
   * Esta copia es la de la Microsoft Store: Windows no ve lo que cambia en sus ajustes, así que
   * no puede quitarle ni Impr Pant ni Win+Mayús+S (`snipping::windows_ve_el_registro` en Rust).
   */
  storeBuild: boolean;
}

export interface CacheStats {
  bytes: number;
  sessions: number;
}

export const EVENTS = {
  overlayShow: "winshotx://overlay-show",
  overlayHide: "winshotx://overlay-hide",
  recordingTick: "winshotx://recording-tick",
  recordingStopped: "winshotx://recording-stopped",
  sessionReady: "winshotx://session-ready",
  exportProgress: "winshotx://export-progress",
  settingsChanged: "winshotx://settings-changed",
  /** Lo manda la bandeja cuando se pide mirar si hay version nueva. */
  checkUpdate: "winshotx://check-update",
  /** La ventana de ajustes vuelve a estar a la vista: toca refrescar lo de dentro. */
  settingsShown: "winshotx://settings-shown",
  shortcutsChanged: "winshotx://shortcuts-changed",
  /** El anillo de los últimos segundos se ha encendido, apagado o ha guardado algo. */
  replay: "winshotx://replay",
  /**
   * El menú de la bandeja se acaba de abrir: que vuelva a leer lo que enseña. Lleva el
   * número de esa apertura, que la página devuelve en `resizeTrayMenu`.
   */
  trayMenuOpened: "winshotx://tray-menu-opened",
  /** «Esta pantalla es la 2», enseñado en esa pantalla un par de segundos. */
  screenNumber: "winshotx://screen-number",
  /** El vídeo de vista previa de una sesión ya está escrito, y con él llega el play. */
  sessionPreview: "winshotx://session-preview",
  /** Las miniaturas de la tira ya están: el editor vuelve a pedir los fotogramas. */
  sessionThumbs: "winshotx://session-thumbs",
  /**
   * Lo que hay elegido en la barra del overlay.
   *
   * Hay un overlay por monitor, cada uno con su propio React y su propia barra, y las
   * teclas solo llegan al que tiene el foco. Sin esto, pulsar "pantalla entera" numeraba
   * una sola pantalla y las otras dos se quedaban como si nada.
   */
  overlayMode: "winshotx://overlay-mode",
  /** "Que la pantalla numero N se capture entera", venga la orden de donde venga. */
  overlayTakeScreen: "winshotx://overlay-take-screen",
  /**
   * Segundos que le quedan al temporizador. Rust manda el numero de partida al
   * ensennar la ventanita y un cero al acabar; entre medias cuenta la propia pagina.
   */
  countdown: "winshotx://countdown",
} as const;

/** Lo que viaja en `overlayMode`: el estado de la barra, igual en todas las pantallas. */
export interface OverlayModeState {
  mode: CaptureMode;
  fullScreen: boolean;
  /** Si al soltar el recorte sale la barra de acciones. Es `captureFlow` en vivo. */
  withToolbar: boolean;
}

/**
 * Lo que el menú de la bandeja pregunta antes de pintarse.
 *
 * Se pide cada vez que se abre, no una vez al arrancar: el anillo puede haberse encendido
 * desde los ajustes, y una grabación puede estar en marcha desde el atajo.
 */
export interface TrayMenuState {
  version: string;
  recording: boolean;
  replay: boolean;
  captureShortcut: string;
  recordShortcut: string;
  replayShortcut: string;
}

/** Las entradas del menú de la bandeja, con los mismos nombres que entiende Rust. */
/** Una captura que ya está guardada, para volver a ella desde el menú de la bandeja. */
export interface CapturaReciente {
  path: string;
  nombre: string;
  /** Hace cuántos segundos se guardó. */
  haceSegundos: number;
}

export type TrayMenuAction =
  | "capture"
  | "record"
  | "replay"
  | "folder"
  | "settings"
  | "update"
  | "quit";
