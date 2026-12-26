/**
 * Genera la web en los otros idiomas a partir de la española: /en/, /zh/ y /ru/.
 *
 *   node frontlaxweb/generar-en.mjs              escribe todo (se llama «en» desde que solo había uno más)
 *   node frontlaxweb/generar-en.mjs --faltan=X   si falta alguna traducción, la lista en X, en JSON
 *   node frontlaxweb/generar-en.mjs --borrador   escribe igual, con lo que falte en inglés: solo para mirar
 *
 * Cada idioma necesita su propia URL: un boton que cambia los textos con JavaScript deja a
 * Google y a los rastreadores de las IA viendo solo la version espanola. Los textos ingleses
 * viven en los atributos data-en de cada pagina, y el chino y el ruso salen de ese inglés con
 * los diccionarios de idiomas/ (cómo, en idiomas.mjs). Aqui solo hay que aplicarlos.
 *
 * Al tocar un texto de la web hay que traducirlo también en idiomas/zh.json y ru.json: sin su
 * frase, esto se para y dice cuáles faltan.
 *
 * Paginas: index.html -> en/index.html, docs/ -> en/docs/, privacidad/ -> en/privacy/,
 * soporte/ -> en/support/, novedades/ -> en/changelog/ (esta la escribe antes
 * generar-novedades.mjs) y las de generar-paginas.mjs. En /zh/ y /ru/, con esos mismos nombres.
 */
import { readFile, writeFile, mkdir, readdir } from "node:fs/promises";
import { existsSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { sincronizarCromo } from "./cromo.mjs";
import { comprobarPaginas } from "./comprobar-paginas.mjs";
import { BASE, IDIOMAS, SITIO, idiomaDe, rutaDe, ponerSelector, ponerAlternativas, cargarTraductor, desescapar, escaparAtributo } from "./idiomas.mjs";

const aqui = dirname(fileURLToPath(import.meta.url));

// Lo primero, las páginas por problema y las «alternativa a»: escriben su bloque en el pie de
// la portada, y todo lo de abajo copia ese pie.
const { NUEVAS } = await import("./generar-paginas.mjs");

// Primero la página de novedades, que sale de novedades/versiones.json. Así el despliegue,
// que corre este script y para si algo cambia, también se entera de un JSON tocado sin
// volver a generar su página.
await import("./generar-novedades.mjs");

// Y la comparativa de la portada, que sale de comparativa.mjs.
await import("./generar-comparativa.mjs");

// Y la barra de arriba, el pie y los dibujos de la guía, la privacidad y la 404, que se
// copian de la portada: si alguien toca el menú de la portada, aquí se reparte, y el
// despliegue para hasta que el cambio esté commiteado en todas.
for (const archivo of await sincronizarCromo(aqui)) console.log(`${archivo}: barra y pie de la portada`);

/** Lo traducido se marca mientras se trabaja, para saber después qué se ha quedado sin tocar. */
const [ABRE, CIERRA] = ["\u0001", "\u0002"];

/** Lo que se lee igual en todos los idiomas: nombres, siglas, teclas y órdenes. */
const NOMBRES = /^(winshotx(\.com)?|buymeacoffee\.com\/munito|C:\\Users\\.*|MIT|PowerShell|ES|EN|RU|[A-Z][\w ]+: Mac|GitHub|Microsoft Store|Munir Torres|munito\.dev|Linux|Windows( 1[01])?|Mac(OS)?|macOS|MP4|GIF|PNG|JPG|WebP|HEX|RGB|OCR|MCP|FPS|fps|px|ms|MB|KB|ShareX|Greenshot|Flameshot|ScreenToGif|OBS( Studio)?|Lightshot|PicPick|Snagit|Game Bar|Xbox Game Bar|winget|Demo de winshotx|Español|English|中文|Русский|REC|Ctrl|Shift|Alt|Esc|Win|Enter|Tab|Impr Pant)$/;
const seLeeIgual = (t) => NOMBRES.test(t) || !/\p{L}{2,}/u.test(t.replace(/\b(MB|KB|GB|px|ms|fps|MP4|GIF|PNG|JPG|HEX)\b/g, ""));

/**
 * Pone una página en otro idioma: sus textos (data-en), los que no se ven (title, aria-label y
 * el alt de las fotos), las fotos con texto dentro y los nombres de las páginas en los enlaces.
 */
function traducir(html, L, tr, donde) {
  const poner = (ingles, espanol) => ABRE + tr(ingles, espanol, donde) + CIERRA;
  const ponerAtributo = (ingles, espanol) => ABRE + escaparAtributo(tr(desescapar(ingles), espanol && desescapar(espanol), donde)) + CIERRA;

  const traducible = /<([a-z0-9]+)((?:[^>"]|"[^"]*")*?\sdata-en="([^"]*)"(?:[^>"]|"[^"]*")*)>([\s\S]*?)<\/\1>/g;
  html = html.replace(traducible, (_todo, tag, atributos, ingles, espanol) => {
    const limpios = atributos
      .replace(/\sdata-en="(?:[^"]*)"/, "")
      .replace(/\sdata-html(?==|\s|$)/, "");
    return `<${tag}${limpios}>${poner(desescapar(ingles), espanol)}</${tag}>`;
  });

  html = html.replace(/\stitle="([^"]*)"((?:[^>"]|"[^"]*")*?)\sdata-titulo-en="([^"]*)"/g,
    (_t, espanol, medio, ingles) => ` title="${ponerAtributo(ingles, espanol)}"${medio}`);
  html = html.replace(/\sdata-titulo-en="[^"]*"/g, "");

  // Los aria-label son invisibles para quien revisa la pagina, asi que se quedaban en
  // espanol sin que nadie lo notara. Mismo apano que los tooltips.
  html = html.replace(/\saria-label="([^"]*)"((?:[^>"]|"[^"]*")*?)\sdata-aria-en="([^"]*)"/g,
    (_t, espanol, medio, ingles) => ` aria-label="${ponerAtributo(ingles, espanol)}"${medio}`);
  html = html.replace(/\sdata-aria-en="([^"]*)"((?:[^>"]|"[^"]*")*?)\saria-label="([^"]*)"/g,
    (_t, ingles, medio, espanol) => `${medio} aria-label="${ponerAtributo(ingles, espanol)}"`);
  html = html.replace(/\sdata-aria-en="[^"]*"/g, "");

  // Las imágenes con texto dentro tienen una foto por idioma: la inglesa va al lado en
  // data-src-en (o data-href-en, en un preload) y su texto alternativo en data-alt-en. La de los
  // demás idiomas se llama igual con su sigla, y si no está, vale la inglesa. La ruta se escribe
  // como se ve desde la página española; la de cada página la pone `enSuSitio`.
  const suFoto = (ruta) => {
    if (L === "en") return ruta;
    const otra = ruta.replace("/en-us-", `/${idiomaDe(L).tienda}-`).replace(/-en\.webp/, `-${L}.webp`).replace(/\?v=[a-f0-9]+$/, "");
    return existsSync(join(aqui, otra.replace(/^(\.\.\/)+/, ""))) ? otra : ruta;
  };
  for (const atributo of ["src", "href", "alt"]) {
    const conIngles = new RegExp(`\\s${atributo}="([^"]*)"((?:[^>"]|"[^"]*")*?)\\sdata-${atributo}-en="([^"]*)"`, "g");
    html = html.replace(conIngles, (_t, espanol, medio, ingles) => ` ${atributo}="${atributo === "alt" ? ponerAtributo(ingles, espanol) : suFoto(ingles)}"${medio}`);
  }

  // Cada página se llama distinto fuera del español (/novedades/ y /en/changelog/): los enlaces
  // relativos que van a ellas cambian de nombre. Los absolutos los pone `enSuSitio`.
  for (const p of SITIO) {
    if (p.es !== p.en) html = html.replace(new RegExp(`href="((?:\\.\\./)*)${p.es}/(#[^"]*)?"`, "g"), `href="$1${p.en}/$2"`);
  }
  return html;
}

const UNIDADES = /^[\d.,]+ (MB|KB|GB|ms)$/;
const EN_RUSO = { MB: "МБ", KB: "КБ", GB: "ГБ", ms: "мс" };
const enRuso = (t) => t.replace(".", ",").replace(/ (\w+)$/, (_, u) => ` ${EN_RUSO[u]}`);

/**
 * Lo que no llevaba data-en porque en español y en inglés se escribe igual («Editor», «No»): en
 * chino y en ruso sí cambia. Todo texto que quede fuera de lo traducido tiene que ser un nombre
 * (NOMBRES) o estar en el diccionario. Las medidas sueltas («33 MB») cambian de letras en ruso.
 */
function traducirLoSuelto(html, L, tr, donde) {
  const trozos = html.split(new RegExp(`(${ABRE}[\\s\\S]*?${CIERRA}|<script[\\s\\S]*?</script>|<style[\\s\\S]*?</style>|<!--[\\s\\S]*?-->|<details class="idiomas">[\\s\\S]*?</details>|<(?:code|kbd|pre)\\b[\\s\\S]*?</(?:code|kbd|pre)>|<[^>]*>)`));
  return trozos
    .map((trozo, i) => {
      if (i % 2 === 0) {
        const t = trozo.replace(/\s+/g, " ").trim();
        if (L === "ru" && UNIDADES.test(t)) return trozo.replace(t, enRuso(t));
        return !t || seLeeIgual(desescapar(t)) ? trozo : trozo.replace(trozo.trim(), () => tr(t, t, `${donde} (sin data-en)`));
      }
      if (!trozo.startsWith("<") || /^<(script|style|!--|details class="idiomas"|code|kbd|pre|meta|link)/.test(trozo)) return trozo;
      return trozo.replace(/\s(aria-label|title|alt|placeholder)="([^"\u0001]+)"/g, (todo, cual, valor) =>
        seLeeIgual(desescapar(valor)) ? todo : ` ${cual}="${escaparAtributo(tr(desescapar(valor), desescapar(valor), `${donde} (${cual} sin data)`))}"`);
    })
    .join("");
}

/**
 * Pone la version en la URL del CSS y del JS.
 *
 * GitHub Pages sirve el HTML con 10 minutos de cache y los recursos con 4 horas, asi que
 * al publicar un cambio de estilos hay una ventana larga en la que el visitante que ya
 * habia entrado se lleva la pagina nueva con el CSS viejo: los iconos salen a tamano
 * natural y la barra se descoloca. Con la huella del archivo en la URL, un cambio de
 * contenido es una URL distinta y el navegador no puede servir la de antes.
 */
function versionar(html, huellas) {
  return html
    .replace(
      /((?:\.\.\/)*)(estilos\.css|demo\.js|cruceta\.js|leer\.js)(\?v=[a-f0-9]+)?/g,
      (_todo, subir, archivo) => `${subir}${archivo}?v=${huellas[archivo]}`,
    )
    // Las fotos de img/, lo mismo. Cloudflare las guarda 7 días en su caché, así que el
    // 15-nov, después de rehacerlas desde la 0.5, la del editor seguía saliendo la vieja (con
    // el fondo morado) a quien la pidiera: con su huella, una foto nueva es otra dirección.
    // Solo las rutas relativas (detrás de una comilla): la absoluta del JSON-LD no se toca.
    .replace(/(["'])((?:\.\.\/)*)img\/([a-z0-9-]+\.webp)(\?v=[a-f0-9]+)?/g, (todo, comilla, subir, foto) => {
      if (!huellasFotos[foto]) throw new Error(`la página pide img/${foto} y no existe`);
      return `${comilla}${subir}img/${foto}?v=${huellasFotos[foto]}`;
    });
}

// Las fotos son binarias: la huella es la de sus bytes, iguales en Windows y en el servidor.
const huellasFotos = Object.fromEntries(
  await Promise.all(
    (await readdir(join(aqui, "img")))
      .filter((foto) => foto.endsWith(".webp"))
      .map(async (foto) => [
        foto,
        createHash("sha256").update(await readFile(join(aqui, "img", foto))).digest("hex").slice(0, 8),
      ]),
  ),
);

const huellas = Object.fromEntries(
  await Promise.all(
    ["estilos.css", "demo.js", "cruceta.js", "leer.js"].map(async (archivo) => [
      archivo,
      // El texto se normaliza a saltos de linea de Unix antes de la huella: en Windows el
      // archivo esta en disco con CRLF y en el servidor con LF, y sin esto cada uno
      // calcularia una huella distinta y la comprobacion del despliegue no cuadraria nunca.
      createHash("sha256")
        .update((await readFile(join(aqui, archivo), "utf8")).replaceAll("\r\n", "\n"))
        .digest("hex")
        .slice(0, 8),
    ]),
  ),
);

/**
 * Construye el bloque FAQPage a partir de las preguntas que la pagina ENSENA.
 *
 * Escribirlo a mano se desincroniza en cuanto alguien anade o quita una pregunta, y la
 * politica de Google descalifica el bloque entero si marca algo que no esta visible. Al
 * sacarlo del propio HTML eso no puede pasar, y cada idioma se queda con el suyo.
 */
function construirFaq(html, idioma) {
  if (!html.includes("data-faq")) return html;

  const seccion = html.match(/<section id="preguntas"[^>]*>([\s\S]*?)<\/section>/);
  if (!seccion) throw new Error("no aparece la seccion de preguntas");

  // Las marcas de dentro de una respuesta (un enlace, una tecla) van pegadas a su texto: con un
  // espacio en su lugar salía «Ctrl + Shift + 5 , arrastra».
  const soloTexto = (s) =>
    desescapar(s.replace(/<[^>]+>/g, "")).replace(/\s+/g, " ").trim();

  // docs/ enseña el FAQ como h3+p sueltos; la portada lo mete en un acordeón animado
  // con el chevron y el <div class="faq-cajon"> de por medio. Cualquier cosa entre el
  // </h3> y el <p> de la respuesta vale, con tal de que sea el <p> que le corresponde.
  const pares = [
    ...seccion[1].matchAll(/<h3[^>]*>([\s\S]*?)<\/h3>[\s\S]*?<p[^>]*>([\s\S]*?)<\/p>/g),
  ];
  if (!pares.length) throw new Error("la seccion de preguntas no tiene ningun par h3 + p");

  const bloque = {
    "@context": "https://schema.org",
    "@type": "FAQPage",
    inLanguage: idiomaDe(idioma).lang,
    mainEntity: pares.map(([, pregunta, respuesta]) => ({
      "@type": "Question",
      name: soloTexto(pregunta),
      acceptedAnswer: { "@type": "Answer", text: soloTexto(respuesta) },
    })),
  };

  return html.replace(
    /<script type="application\/ld\+json" data-faq>[\s\S]*?<\/script>/,
    `<script type="application/ld+json" data-faq>
${JSON.stringify(bloque, null, 2)}
</script>`,
  );
}
/**
 * Las descripciones viven en atributos y no pueden llevar data-en, asi que aqui va la
 * frase espannola ENTERA y su traduccion.
 *
 * Eso las hace fragiles: cambiar una coma en el HTML deja la clave sin casar y la pagina
 * inglesa se queda con la frase en castellano, sin que nada falle. Paso de verdad, con el
 * tamanno del instalador: la meta description inglesa estuvo en espannol desde que el
 * numero cambio de 2,2 a 2,49 MB. Por eso, al final del archivo, se comprueba que TODAS
 * las claves se hayan usado en alguna pagina.
 */
const ATRIBUTOS = {
  'content="Alternativa libre a la Herramienta de Recortes de Windows: captura de región, grabación en GIF y MP4 y un editor con línea de tiempo y estudio. Enseña la selección ya pintada 114 ms después del atajo, con tres pantallas, y gasta 33 MB. Instalador de 3,09 MB, sin cuenta y sin nube."':
    'content="Free and open source alternative to the Windows Snipping Tool: region capture, GIF and MP4 recording and an editor with a timeline and a studio. Shows the selection already painted 114 ms after the shortcut, with three screens, and uses 33 MB. A 3.09 MB installer, no account and no cloud."',
  'content="winshotx · captura y grabación de pantalla para Windows y Linux"':
    'content="winshotx · screenshots and screen recording for Windows and Linux"',
  'content="La Herramienta de Recortes tarda 920 ms y gasta 253 MB. Esta la enseña ya pintada en 114 ms con tres pantallas y gasta 33 MB, graba GIF y trae editor. 3,09 MB, código abierto."':
    'content="The Snipping Tool takes 920 ms and 253 MB. This one shows it already painted in 114 ms with three screens and uses 33 MB, records GIF and ships an editor. 3.09 MB, open source."',
  'content="La Herramienta de Recortes tarda 920 ms y gasta 253 MB. Esta la enseña ya pintada en 114 ms con tres pantallas y gasta 33 MB. 3,09 MB, código abierto."':
    'content="The Snipping Tool takes 920 ms and 253 MB. This one shows it already painted in 114 ms with three screens and uses 33 MB. 3.09 MB, open source."',
  'content="winshotx, «Crop the screen before you blink»: 114 ms, instalador de 3,09 MB, gratis y de código abierto, junto a su ventana de ajustes"':
    'content="winshotx: 114 ms against the Snipping Tool\'s 920 ms"',
  'content="winshotx no recoge nada: ni cuentas, ni telemetría, ni analítica. Aquí están, una por una, las únicas conexiones que hace la aplicación y para qué usa cada permiso de Windows."':
    'content="winshotx collects nothing: no accounts, no telemetry, no analytics. Here, one by one, are the only connections the app makes and what it uses each Windows permission for."',
  'content="No recoge nada. Las únicas conexiones que hace la aplicación, una por una."':
    'content="It collects nothing. The only connections the app makes, one by one."',
  'content="Privacidad de winshotx"': 'content="winshotx privacy"',
  'content="Cómo pedir ayuda o avisar de un fallo de winshotx, las preguntas de siempre, dónde guarda tus capturas y tus ajustes, y cómo se desinstala del todo."':
    'content="How to get help or report a bug in winshotx, the questions that always come up, where it keeps your screenshots and settings, and how to uninstall it completely."',
  'content="Pedir ayuda, avisar de un fallo, dónde están tus datos y cómo se desinstala."':
    'content="Getting help, reporting a bug, where your data is and how to uninstall it."',
  'content="Soporte de winshotx"': 'content="winshotx support"',
  'content="Cómo se usa winshotx: instalación, atajos de teclado, captura de región con lupa, grabación en GIF y MP4, el editor con su línea de tiempo y su estudio, exportación y ajustes."':
    'content="How winshotx works: install, keyboard shortcuts, region capture with a magnifier, GIF and MP4 recording, the editor with its timeline and studio, export and settings."',
  'content="Guía de winshotx"': 'content="winshotx documentation"',
  'content="Lo que trae cada versión de winshotx, de la más nueva a la primera, con el enlace a su publicación en GitHub."':
    'content="What each version of winshotx brings, newest first, with a link to its release on GitHub."',
  'content="Novedades de winshotx"': "content=\"What's new in winshotx\"",
  'content="Instalación, atajos, captura de región, grabación en GIF y MP4, el editor con su estudio y exportación."':
    'content="Install, shortcuts, region capture, GIF and MP4 recording, the editor with its studio and export."',
  'content="Instalación, atajos, captura de región, grabación en GIF y MP4, editor y exportación."':
    'content="Install, shortcuts, region capture, GIF and MP4 recording, the editor and export."',
};

/** Las de las páginas de generar-paginas.mjs, que ya traen sus textos en los dos idiomas. */
const deNuevas = (p) => Object.fromEntries(
  [["descripcion", p.descripcion], ["titulo", p.titulo]].map(([, t]) => [`content="${escaparAtributo(t.es)}"`, `content="${escaparAtributo(t.en)}"`]),
);

/** Lo que cambia por estar en otra carpeta y en otro idioma: direcciones, rutas, hreflang y la foto de compartir. */
function enSuSitio(html, pagina, L, tr) {
  const [suya, nueva] = [`${BASE}${rutaDe(pagina, "es")}`, `${BASE}${rutaDe(pagina, L)}`];
  const cambia = (de, a) => {
    if (!html.includes(de)) throw new Error(`${pagina.id}: no aparece ${de}`);
    html = html.replaceAll(de, a);
  };
  cambia('<html lang="es">', `<html lang="${idiomaDe(L).lang}">`);
  cambia(`<link rel="canonical" href="${suya}">`, `<link rel="canonical" href="${nueva}">`);
  cambia(`<meta property="og:url" content="${suya}">`, `<meta property="og:url" content="${nueva}">`);
  cambia(`${BASE}social.png`, `${BASE}social-en.png`);
  if (pagina.id === "portada") {
    cambia(`"url": "${BASE}"`, `"url": "${nueva}"`);
    const foto = existsSync(join(aqui, "img", `editor-${L}.webp`)) ? L : "en";
    cambia(`"screenshot": "${BASE}img/editor-es.webp"`, `"screenshot": "${BASE}img/editor-${foto}.webp"`);
  } else {
    cambia(`"item": "${BASE}" }`, `"item": "${BASE}${L}/" }`);
    const miga = pagina.miga ?? NUEVAS.find((p) => p.es === pagina.es).miga;
    cambia(`"name": ${JSON.stringify(miga.es)}, "item": "${suya}" }`, `"name": ${JSON.stringify(tr(miga.en, miga.es, `${pagina.id} (miga)`))}, "item": "${nueva}" }`);
  }
  // Todo lo que cuelga de la raíz queda un nivel más arriba.
  html = html.replace(/\s(src|href)="((?:\.\.\/)*)((?:logo\.svg|favicon\.ico|apple-touch-icon\.png|estilos\.css|demo\.js|cruceta\.js|leer\.js|img\/|novedades\/[^"/]+\.(?:png|webp))[^"]*)"/g, ' $1="../$2$3"');
  return ponerAlternativas(ponerSelector(html, pagina.id, L), pagina.id, L);
}

/** Lo que dice la demo mientras se usa vive en demo.js en español y en inglés: aquí sale en los demás. */
const demo = await readFile(join(aqui, "demo.js"), "utf8");
const deLaDemo = (nombre) => {
  const cuerpo = demo.match(new RegExp(`const ${nombre} = (\\{[\\s\\S]*?\\n\\});`));
  if (!cuerpo) throw new Error(`demo.js no tiene ${nombre}`);
  return new Function(`return ${cuerpo[1]}`)();
};
const [FRASES, FRASES_DEDO] = [deLaDemo("FRASES"), deLaDemo("FRASES_DEDO")];
const frasesDe = (tr) => {
  const pasar = (frases) => Object.fromEntries(Object.entries(frases).map(([k, [es, en]]) => [k, tr(en, es, `demo.js: ${k}`)]));
  return `<script>window.FRASES_DEMO = ${JSON.stringify({ raton: pasar(FRASES), dedo: pasar(FRASES_DEDO) })};</script>\n`;
};

/** Que claves de ATRIBUTOS ha encontrado de verdad alguna pagina. */
const usadas = new Set();
const enIngles = (ingles) => ingles;
const traductores = Object.fromEntries(await Promise.all(["zh", "ru"].map(async (L) => [L, await cargarTraductor(aqui, L)])));
const salidas = [];

for (const pagina of SITIO) {
  const rutaOrigen = join(aqui, pagina.es, "index.html");
  let original = await readFile(rutaOrigen, "utf8");

  // La pagina espanola es el origen, asi que su bloque de preguntas se reescribe aqui
  // mismo: es la unica forma de que el JSON-LD y lo que se ve no se separen nunca.
  const puesto = ponerAlternativas(ponerSelector(versionar(construirFaq(original, "es"), huellas), pagina.id, "es"), pagina.id, "es");
  if (puesto !== original) {
    await writeFile(rutaOrigen, puesto, "utf8");
    original = puesto;
    console.log(`${join(pagina.es, "index.html")}: actualizado`);
  }

  const nueva = NUEVAS.find((p) => p.es === pagina.es);
  const atributos = nueva ? { ...ATRIBUTOS, ...deNuevas(nueva) } : ATRIBUTOS;
  for (const { id: L } of IDIOMAS.slice(1)) {
    const tr = L === "en" ? enIngles : traductores[L].traducir;
    let html = traducir(original, L, tr, pagina.id);
    for (const [es, en] of Object.entries(atributos)) {
      if (html.includes(es)) usadas.add(es);
      const suyo = (t) => desescapar(t.match(/^content="([\s\S]*)"$/)[1]);
      html = html.replaceAll(es, () => `content="${escaparAtributo(tr(suyo(en), suyo(es), `${pagina.id} (descripción)`))}"`);
    }
    html = enSuSitio(html, pagina, L, tr);
    if (L !== "en") {
      html = traducirLoSuelto(html, L, tr, pagina.id);
      if (pagina.id === "portada") html = html.replace(/<script src="[^"]*demo\.js/, (m) => frasesDe(tr) + m);
    }
    html = versionar(construirFaq(html.replaceAll(ABRE, "").replaceAll(CIERRA, ""), L), huellas);
    salidas.push([join(...rutaDe(pagina, L).split("/").filter(Boolean), "index.html"), html]);
  }
}

// La 404 es una sola para toda la web: se traduce sola según la carpeta en la que te has perdido, con los
// textos que le deja aquí escritos cada idioma. Y carga el CSS como las demás, con su huella.
{
  const ruta404 = join(aqui, "404.html");
  const antes = await readFile(ruta404, "utf8");
  const frases = [
    ...[...antes.matchAll(/<([a-z0-9]+)(?:[^>"]|"[^"]*")*?\sdata-en="([^"]*)"(?:[^>"]|"[^"]*")*>([\s\S]*?)<\/\1>/g)].map(([, , en, es]) => [desescapar(en), es]),
    ...[...antes.matchAll(/\saria-label="([^"]*)"[^>]*?\sdata-aria-en="([^"]*)"/g)].map(([, es, en]) => [desescapar(en), desescapar(es)]),
  ];
  const textos = Object.fromEntries(["zh", "ru"].map((L) => [L, Object.fromEntries(frases.map(([en, es]) => [en, traductores[L].traducir(en, es, "404")]))]));
  const paginas = Object.fromEntries(SITIO.filter((p) => p.es !== p.en).map((p) => [`/${p.es}/`, `/${p.en}/`]));
  const datos = `var idiomas = ${JSON.stringify(Object.fromEntries(IDIOMAS.slice(1).map((i) => [i.id, { lang: i.lang, nombre: i.nombre, etiqueta: i.etiqueta }])))};
  var paginas = ${JSON.stringify(paginas)};
  var textos = ${JSON.stringify(textos)};`;
  const marcas = /\/\* idiomas:desde \*\/[\s\S]*?\/\* idiomas:hasta \*\//;
  if (!marcas.test(antes)) throw new Error("la 404 no tiene las marcas idiomas:desde e idiomas:hasta");
  salidas.push(["404.html", versionar(antes.replace(marcas, () => `/* idiomas:desde */\n  ${datos}\n  /* idiomas:hasta */`), huellas)]);
}

// Una clave que no aparece en ninguna pagina es una frase que se ha quedado en espannol al
// otro lado, y sin esto no se entera nadie: la pagina se genera igual y parece correcta.
const huerfanas = Object.keys(ATRIBUTOS).filter((es) => !usadas.has(es));
if (huerfanas.length) {
  console.error("Estas frases ya no estan en el HTML espannol, asi que su traduccion no se aplica:");
  for (const es of huerfanas) console.error(`  ${es}`);
  console.error("Cambia la clave en ATRIBUTOS por el texto que hay ahora, o quitala.");
  process.exit(1);
}

// Y una frase sin traducir para antes de escribir nada: ninguna página sale medio en inglés.
const faltan = Object.entries(traductores).filter(([, t]) => t.faltan.size);
const lista = process.argv.find((a) => a.startsWith("--faltan="));
if (lista) await writeFile(lista.slice(9), JSON.stringify(Object.fromEntries(faltan.map(([L, t]) => [L, t.pendientes()])), null, 1), "utf8");
if (faltan.length) {
  for (const [L, t] of faltan) {
    console.error(`\nA idiomas/${L}.json le faltan ${t.faltan.size} frases:`);
    for (const [ingles, { donde }] of [...t.faltan].slice(0, 40)) console.error(`  [${donde}] ${ingles}`);
    if (t.faltan.size > 40) console.error("  … (la lista entera, con --faltan=archivo.json)");
  }
  if (!process.argv.includes("--borrador")) process.exit(1);
}
for (const [L, t] of Object.entries(traductores)) {
  const sobran = t.sobran();
  if (sobran.length) console.log(`idiomas/${L}.json: ${sobran.length} frases que ya no usa ninguna página: ${sobran.slice(0, 5).map((s) => `«${s.slice(0, 60)}»`).join(", ")}`);
}

for (const [ruta, html] of salidas) {
  const salida = join(aqui, ruta);
  await mkdir(dirname(salida), { recursive: true });
  await writeFile(salida, html, "utf8");
}
console.log(`${salidas.length} páginas escritas: ${SITIO.length} en ${IDIOMAS.slice(1).map((i) => i.id).join(", ")}, y la 404`);

// Y las páginas nuevas, ya en los cuatro idiomas: una que no cumpla no se publica.
const { fallos } = await comprobarPaginas(aqui);
if (fallos.length) {
  for (const fallo of fallos) console.error(`MAL ${fallo}`);
  process.exit(1);
}
