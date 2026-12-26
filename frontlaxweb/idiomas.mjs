/**
 * Los idiomas de la web, y la traducción al chino y al ruso.
 *
 * El español es el origen y lleva al lado su inglés (los data-en de cada página). El chino y el ruso salen
 * del inglés con un diccionario, `idiomas/zh.json` y `idiomas/ru.json`: la frase inglesa entera y su
 * traducción. Una frase inglesa que en español son dos cosas distintas se escribe «Support||Soporte».
 *
 * Nada a medias: si a una página le falta una frase, generar-en.mjs no la escribe a medias, se para y
 * enseña la lista de lo que falta. Un número que cambia (el peso del instalador, una versión) no rompe
 * nada: la frase se reconoce igual y se cambia el número en la traducción.
 */
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { TODAS } from "./paginas.mjs";

export const BASE = "https://winshotx.com/";

/**
 * `id` es la carpeta (el español vive en la raíz), `lang` lo que se declara en el HTML y en hreflang (el
 * chino, con su escritura: simplificado), y `tienda` el nombre con el que Microsoft llama a su insignia.
 */
export const IDIOMAS = [
  { id: "es", nombre: "Español", lang: "es", og: "es_ES", etiqueta: "Idioma", tienda: "es" },
  { id: "en", nombre: "English", lang: "en", og: "en_US", etiqueta: "Language", tienda: "en-us" },
  { id: "zh", nombre: "中文", lang: "zh-Hans", og: "zh_CN", etiqueta: "语言", tienda: "zh-cn" },
  { id: "ru", nombre: "Русский", lang: "ru", og: "ru_RU", etiqueta: "Язык", tienda: "ru" },
];
export const idiomaDe = (id) => IDIOMAS.find((i) => i.id === id);

/** Cada página con su nombre en español y el que llevan las demás (en inglés, también en /zh/ y /ru/). */
export const SITIO = [
  { id: "portada", es: "", en: "" },
  { id: "docs", es: "docs", en: "docs", miga: { es: "Docs", en: "Docs" } },
  { id: "privacidad", es: "privacidad", en: "privacy", miga: { es: "Privacidad", en: "Privacy" } },
  { id: "soporte", es: "soporte", en: "support", miga: { es: "Soporte", en: "Support" } },
  { id: "novedades", es: "novedades", en: "changelog", miga: { es: "Novedades", en: "What's new" } },
  ...TODAS.map((p) => ({ id: p.es, es: p.es, en: p.en })),
];
export const paginaDe = (id) => SITIO.find((p) => p.id === id);

/** «docs/», «zh/docs/», «» para la portada española. */
export const rutaDe = (pagina, L) => [L === "es" ? "" : L, L === "es" ? pagina.es : pagina.en].filter(Boolean).map((t) => `${t}/`).join("");

/* ------------------------------------------------------------- lo que lleva cada página */
const SELECTOR = /<details class="idiomas">[\s\S]*?<\/details>/;
const flecha = '<svg aria-hidden="true"><use href="#i-chevron-down"/></svg>';
const puesto = '<svg aria-hidden="true"><use href="#i-check"/></svg>';

/** El selector: la misma página en los cuatro. La 404 se sirve en cualquier dirección y va desde la raíz. */
export function ponerSelector(html, idPagina, L) {
  if (!SELECTOR.test(html)) throw new Error(`${idPagina}: no tiene el selector de idioma`);
  const suya = idiomaDe(L);
  const pagina = paginaDe(idPagina);
  const subir = pagina ? "../".repeat(rutaDe(pagina, L).split("/").length - 1) : "/";
  const enlaces = IDIOMAS.map((i) => {
    const aqui = i.id === L;
    const a = `${subir}${rutaDe(pagina ?? paginaDe("portada"), i.id)}` || "./";
    return `          <a href="${a}" hreflang="${i.lang}" lang="${i.lang}"${aqui ? ' aria-current="true"' : ""}>${i.nombre}${aqui ? puesto : ""}</a>`;
  });
  return html.replace(SELECTOR, () => `<details class="idiomas">
        <summary aria-label="${suya.etiqueta}: ${suya.nombre}"><span lang="${suya.lang}">${suya.nombre}</span>${flecha}</summary>
        <div class="idiomas-panel">
${enlaces.join("\n")}
        </div>
      </details>`);
}

/** Las líneas de <head> que dicen en qué idiomas está esta página y dónde. */
export function ponerAlternativas(html, idPagina, L) {
  const pagina = paginaDe(idPagina);
  const alt = [...IDIOMAS.map((i) => [i.lang, i.id]), ["x-default", "es"]]
    .map(([lang, id]) => `<link rel="alternate" hreflang="${lang}" href="${BASE}${rutaDe(pagina, id)}">\n`).join("");
  const og = `<meta property="og:locale" content="${idiomaDe(L).og}">\n${IDIOMAS.filter((i) => i.id !== L)
    .map((i) => `<meta property="og:locale:alternate" content="${i.og}">\n`).join("")}`;
  const cambia = (patron, nuevo) => {
    if (!patron.test(html)) throw new Error(`${idPagina}: no aparece ${patron}`);
    html = html.replace(patron, () => nuevo);
  };
  cambia(/(<link rel="alternate" hreflang="[^>]*>\n)+/, alt);
  cambia(/<meta property="og:locale" [^>]*>\n(<meta property="og:locale:alternate" [^>]*>\n)*/, og);
  return html;
}

/* ------------------------------------------------------------------- el diccionario */
export const desescapar = (t) =>
  t.replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&quot;", '"').replaceAll("&#39;", "'").replaceAll("&amp;", "&");
export const escaparAtributo = (t) =>
  t.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

const MESES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MESES_RU = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const fecha = { zh: (d, m, a) => `${a} 年 ${m + 1} 月 ${d} 日`, ru: (d, m, a) => `${d} ${MESES_RU[m]} ${a}` };
const version = { zh: (a, b) => (b ? `版本 ${a} 至 ${b}` : `版本 ${a}`), ru: (a, b) => (b ? `Версии с ${a} по ${b}` : `Версия ${a}`) };
const tramo = { zh: (a, b) => `${a} 至 ${b}`, ru: (a, b) => `с ${a} по ${b}` };

/** Lo que se traduce con una regla y no con una frase: las versiones y sus fechas. */
function porRegla(t, L) {
  const V = "(\\d+(?:\\.\\d+)+)";
  let m = t.match(new RegExp(`^(<a [^>]*>)?Versions? ${V}(?: to ${V})?(</a>)? · (\\d+) (${MESES.join("|")}) (\\d{4})$`));
  if (m) return `${m[1] ?? ""}${version[L](m[2], m[3])}${m[4] ?? ""} · ${fecha[L](Number(m[5]), MESES.indexOf(m[6]), m[7])}`;
  m = t.match(new RegExp(`^${V} to ${V}$`));
  return m ? tramo[L](m[1], m[2]) : null;
}

const NUMERO = /\d+(?:[.,]\d+)*/g;
const sinNumeros = (t) => t.replace(NUMERO, "#");
/** El ruso escribe 3,09 donde el inglés 3.09; una versión (0.6.6) no cambia, y el inglés separa los miles con coma. */
const numero = (n, L) => (L !== "ru" ? n : /^\d+\.\d+$/.test(n) ? n.replace(".", ",") : /^\d{1,3}(,\d{3})+$/.test(n) ? n.replaceAll(",", " ") : n);

export async function cargarTraductor(aqui, L) {
  const ruta = join(aqui, "idiomas", `${L}.json`);
  const dic = existsSync(ruta) ? JSON.parse(await readFile(ruta, "utf8")) : {};
  const porForma = new Map();
  for (const k of Object.keys(dic)) {
    const forma = sinNumeros(k);
    if (forma !== k) porForma.set(forma, [...(porForma.get(forma) ?? []), k]);
  }
  const usadas = new Set();
  const faltan = new Map();

  /** La misma frase con otro número: el de la traducción se cambia por el nuevo. */
  const conOtroNumero = (clave) => {
    const candidatas = porForma.get(sinNumeros(clave)) ?? [];
    if (candidatas.length !== 1) return null;
    const [antes, ahora] = [candidatas[0].match(NUMERO), clave.match(NUMERO)];
    const cambios = antes.map((n, i) => [n, ahora[i]]).filter(([a, b]) => a !== b);
    let t = dic[candidatas[0]];
    for (const [a, b] of cambios) {
      const viejo = new RegExp(`(?<![\\d.,])${numero(a, L).replace(/[.]/g, "\\.")}(?![\\d]|[.,]\\d)`, "g");
      if (!viejo.test(t)) return null;
      t = t.replace(viejo, numero(b, L));
    }
    usadas.add(candidatas[0]);
    return t;
  };

  /** `ingles` puede llevar marcas; `espanol` solo hace falta para las frases con dos sentidos. */
  const buscar = (ingles, espanol, donde) => {
    const limpio = ingles.replace(/\s+/g, " ").trim();
    if (!/\p{L}/u.test(limpio)) return limpio.replace(NUMERO, (n) => numero(n, L));
    for (const clave of [`${limpio}||${espanol?.replace(/\s+/g, " ").trim()}`, limpio]) {
      if (Object.hasOwn(dic, clave)) { usadas.add(clave); return dic[clave]; }
    }
    const hecha = porRegla(limpio, L) ?? conOtroNumero(limpio);
    if (hecha !== null) return hecha;
    // Con dos españoles distintos, son dos frases: cada una con su clave «inglés||español».
    const es = espanol?.replace(/\s+/g, " ").trim() ?? "";
    if (!faltan.has(limpio)) faltan.set(limpio, { espanoles: new Set(), donde });
    faltan.get(limpio).espanoles.add(es);
    return ingles;
  };
  // En ruso, la cifra no se separa de su unidad ni la preposición de una letra de lo que sigue.
  const atar = (t) => t
    .replace(/(\d) (?=(?:МБ|ГБ|КБ|мс|с|дБ|px|fps|кадр|%)(?!\p{L}))/gu, "$1\u00a0")
    .replace(/(?<![\p{L}\p{N}])([вскоуияаВСКОУИЯА]) (?=\S)/gu, "$1\u00a0");
  const traducir = (ingles, espanol, donde) => {
    const t = buscar(ingles, espanol, donde);
    return L === "ru" && t !== ingles ? atar(t) : t;
  };
  const pendientes = () => [...faltan].flatMap(([ingles, { espanoles, donde }]) =>
    [...espanoles].map((espanol) => ({ clave: espanoles.size > 1 ? `${ingles}||${espanol}` : ingles, espanol, donde })));
  return { traducir, faltan, pendientes, sobran: () => Object.keys(dic).filter((k) => !usadas.has(k)) };
}
