// Publica una version de winshotx: prepara los archivos que espera el
// actualizador y, si se le dice, crea la release en GitHub.
//
//   node scripts/publicar.mjs            solo prepara y enseña lo que haria
//   node scripts/publicar.mjs --publicar  crea la release de verdad
//   ... --linux <carpeta>                 y mete los paquetes de Linux de la CI
//
// Linux sale desde la 0.6.0, asi que se pasa --linux en todas las versiones: sin el, el
// latest.json no lleva Linux y las copias de Linux se quedan sin actualizar. La carpeta es el
// artefacto «winshotx-linux» del run de la CI del MISMO commit que se publica:
//
//   gh run download <run> --repo Mun1to/winshotx --name winshotx-linux --dir <carpeta>
//
// El actualizador de Tauri pide tres cosas en el mismo sitio: el instalador,
// su firma y un latest.json que apunte a ellos. Hacer ese JSON a mano es pedir
// que un dia falte una firma y nadie se entere hasta que alguien no pueda
// actualizar.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { entradasDeLinux } from "./linux-en-latest.mjs";
import { comprobarFirma } from "./minisign.mjs";

const raiz = process.cwd();
const paquete = JSON.parse(readFileSync(join(raiz, "package.json"), "utf8"));
const version = paquete.version;
const tag = `v${version}`;
const repo = "Mun1to/winshotx";

// package.json manda, pero Cargo.toml lleva la suya y de ella salen el instalador y el
// numero que ve el actualizador. Si se separan, se publica una version con el nombre de otra.
const cargo = readFileSync(join(raiz, "src-tauri", "Cargo.toml"), "utf8");
const enCargo = cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
if (enCargo !== version) {
  console.error(`package.json dice ${version} y src-tauri/Cargo.toml dice ${enCargo}.`);
  console.error("Ponlas iguales antes de publicar.");
  process.exit(1);
}

// Los binarios no salen dentro del proyecto: CARGO_TARGET_DIR los manda a C:\ct.
const target = process.env.CARGO_TARGET_DIR ?? join(raiz, "src-tauri", "target");
const nsis = join(target, "release", "bundle", "nsis");

const instalador = join(nsis, `winshotx_${version}_x64-setup.exe`);
const firma = `${instalador}.sig`;
// Nombre fijo para que el enlace de descarga del README no cambie nunca.
const estable = join(nsis, "winshotx-setup.exe");

for (const archivo of [instalador, firma]) {
  if (!existsSync(archivo)) {
    console.error(`Falta ${archivo}`);
    console.error(
      "Compila antes con la clave de firma puesta:\n" +
        '  export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/winshotx.key)" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""\n' +
        "  pnpm tauri build",
    );
    process.exit(1);
  }
}

// Compilar sin la clave de firma no falla: deja en su sitio el .sig de la version anterior.
// Esa firma no valida el instalador nuevo, asi que el actualizador rechazaria la descarga y no
// nos enterariamos hasta que a alguien le fallara la actualizacion.
const nacimientoExe = statSync(instalador).mtimeMs;
const nacimientoSig = statSync(firma).mtimeMs;
if (nacimientoSig < nacimientoExe - 5000) {
  console.error(`La firma es mas vieja que el instalador:`);
  console.error(`  ${instalador}  ${new Date(nacimientoExe).toISOString()}`);
  console.error(`  ${firma}  ${new Date(nacimientoSig).toISOString()}`);
  console.error("Es el .sig de otra compilacion. Vuelve a compilar con la clave puesta:");
  console.error('  export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/winshotx.key)"');
  process.exit(1);
}

// La fecha solo pilla la firma vieja. Esto pilla tambien la de otra clave, y es la misma
// comprobacion que hara el actualizador en cada ordenador.
const clave = JSON.parse(readFileSync(join(raiz, "src-tauri", "tauri.conf.json"), "utf8")).plugins
  ?.updater?.pubkey;
if (!clave) {
  console.error("src-tauri/tauri.conf.json no lleva plugins.updater.pubkey.");
  process.exit(1);
}
const deWindows = comprobarFirma(readFileSync(instalador), readFileSync(firma, "utf8").trim(), clave);
if (!deWindows.vale) {
  console.error(`La firma de ${instalador} no vale: ${deWindows.motivo}.`);
  console.error("El actualizador rechazaria la descarga. Vuelve a compilar con la clave puesta.");
  process.exit(1);
}

const base = `https://github.com/${repo}/releases/download/${tag}`;
const indice = process.argv.indexOf("--linux");
const carpetaLinux = indice >= 0 ? process.argv[indice + 1] : null;
if (indice >= 0 && (!carpetaLinux || carpetaLinux.startsWith("--"))) {
  console.error("--linux necesita la carpeta donde se bajo el artefacto winshotx-linux.");
  process.exit(1);
}
const linux = carpetaLinux
  ? entradasDeLinux({ carpeta: carpetaLinux, version, base, clave })
  : { plataformas: {}, archivos: [], fallos: [] };
if (linux.fallos.length) {
  console.error("Los paquetes de Linux no estan listos:");
  for (const f of linux.fallos) console.error(`  ${f}`);
  process.exit(1);
}

// El tamanno del instalador esta escrito a mano en los dos README y en la web, y ahi se
// queda cuando cambia: llegaron a convivir cuatro cifras para el mismo archivo (2.3, 2,2,
// 2,35 y 2,50), y una hasta se contradecia con la imagen de su propia insignia. Nadie mira
// eso, asi que lo mira esto, que es el unico sitio donde el numero de verdad esta a mano.
const megas = (statSync(instalador).size / 1e6).toFixed(2);
const bien = new RegExp(`^${megas.replace(".", "[.,]")}$`);

// No vale con buscar cualquier «N,N MB»: la pagina habla tambien de los 3,2 MB por segundo
// que escribe el anillo y de los 438,7 MB que llega a ocupar en disco. Solo se miran las
// cifras que tienen la palabra instalador al lado, que son las que anuncian ESTE archivo.
const CERCA = 70;
const ANUNCIAN = [
  "README.md",
  "README.es.md",
  join("frontlaxweb", "index.html"),
  join("frontlaxweb", "docs", "index.html"),
  join("frontlaxweb", "llms.txt"),
  // El generador del ingles lleva las frases espannolas como clave. Si el tamanno cambia en el
  // HTML y no aqui, la clave deja de encontrarse y el despliegue de la web falla despues de
  // haber publicado la version, que es justo cuando ya no lo mira nadie.
  join("frontlaxweb", "generar-en.mjs"),
];
const desfasados = [];
let veces = 0;
for (const archivo of ANUNCIAN) {
  const ruta = join(raiz, archivo);
  if (!existsSync(ruta)) continue;
  const texto = readFileSync(ruta, "utf8");
  for (const m of texto.matchAll(/(\d+[.,]\d+)\s*(?:%20)?MB/g)) {
    const ventana = texto.slice(Math.max(0, m.index - CERCA), m.index + CERCA);
    if (!/instalador|installer/i.test(ventana)) continue;
    if (bien.test(m[1])) veces++;
    else desfasados.push(`${archivo}: «${m[0]}» en «...${ventana.replace(/\s+/g, " ").slice(20, 95)}...»`);
  }
}
if (desfasados.length) {
  console.error(`El instalador pesa ${megas} MB y esto dice otra cosa:`);
  for (const d of [...new Set(desfasados)]) console.error(`  ${d}`);
  console.error("Cambialo antes de publicar, o la version nueva se anuncia con el peso de otra.");
  process.exit(1);
}
if (!veces) {
  console.error("No he encontrado el tamanno del instalador anunciado en ningun sitio.");
  console.error("O se ha dejado de anunciar, o la palabra «instalador» ya no esta al lado.");
  process.exit(1);
}
console.log(`Instalador: ${megas} MB, y asi lo dicen los ${veces} sitios que lo anuncian.`);

// La web tiene que estar generada y en un commit. Es lo primero que mira `pages.yml`, y si no lo
// esta no la despliega: con la 0.6.8 se vio despues de publicarla, con la web parada en la 0.6.7.
execFileSync(process.execPath, [join(raiz, "frontlaxweb", "generar-en.mjs")], { stdio: "ignore" });
const webSinGuardar = execFileSync("git", ["status", "--porcelain", "frontlaxweb"], { cwd: raiz, encoding: "utf8" });
if (webSinGuardar.trim()) {
  console.error(`La web no esta al dia, y GitHub no la desplegaria:\n${webSinGuardar}`);
  console.error("Revisa esos cambios, haz el commit y repite.");
  process.exit(1);
}
console.log("La web esta generada y en su commit.");

copyFileSync(instalador, estable);

const latest = {
  version,
  notes: `winshotx ${version}`,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      url: `${base}/winshotx-setup.exe`,
      signature: readFileSync(firma, "utf8").trim(),
    },
    ...linux.plataformas,
  },
};

const destino = join(nsis, "latest.json");
writeFileSync(destino, JSON.stringify(latest, null, 2));

// El portable: el .exe suelto dentro de un zip.
//
// Es lo que pide Scoop, que prefiere descomprimir a ejecutar instaladores ajenos, y de paso
// es la version que buscan los que no quieren instalar nada. **Tiene que salir en TODAS las
// versiones**: el manifiesto de Scoop lleva un `autoupdate` que espera este archivo con este
// nombre exacto, asi que la primera version que no lo traiga deja a Scoop sirviendo la
// anterior sin que nadie se entere.
const portable = join(nsis, `winshotx-${version}-portable-x64.zip`);
const exe = join(target, "release", "winshotx.exe");
if (!existsSync(exe)) {
  console.error(`No esta el binario en ${exe}. Compila antes de publicar.`);
  process.exit(1);
}
execFileSync(
  "powershell",
  [
    "-NoProfile",
    "-Command",
    `Remove-Item -Force '${portable}' -ErrorAction SilentlyContinue; ` +
      `Compress-Archive -Path '${exe}' -DestinationPath '${portable}' -CompressionLevel Optimal`,
  ],
  { stdio: "inherit" },
);

const activos = [instalador, estable, firma, destino, portable, ...linux.archivos];
console.log(`winshotx ${version} preparado:`);
for (const a of activos) console.log(`  ${a}`);
console.log(`latest.json: ${Object.keys(latest.platforms).join(", ")}`);
if (!carpetaLinux) console.log("Sin Linux: no se ha pasado --linux.");

// El AppImage no escribe MP4 (no puede usar los codificadores del sistema): sale avisado en
// la app, en el README de Linux y aqui, que es la pagina desde donde se baja.
const notas = [
  "Actualización automática desde la propia app: Ajustes → Actualizaciones.",
  ...(carpetaLinux
    ? [
        "",
        "**Linux** (X11 and GNOME on Wayland): `.deb`, `.rpm` and `.AppImage`. " +
          "The AppImage cannot save MP4, only GIF; the .deb and the .rpm can. " +
          "How to install: [packaging/linux](https://github.com/Mun1to/winshotx/blob/main/packaging/linux/README.md).",
      ]
    : []),
].join("\n");
console.log(`\nNotas de la release:\n${notas}`);

if (!process.argv.includes("--publicar")) {
  console.log("\nNada subido. Repite con --publicar cuando quieras crear la release.");
  process.exit(0);
}

execFileSync(
  "gh",
  [
    "release",
    "create",
    tag,
    ...activos,
    "--repo",
    repo,
    // Sin esto la etiqueta nueva sale de lo que haya en main en GitHub, que puede no ser lo
    // compilado: la version se publica antes de juntar a main, porque cada push a main que toca
    // frontlaxweb/ publica la web, y la web no puede anunciar una version que aun no existe.
    // El commit tiene que estar ya subido (la rama de la CI de Linux lo sube).
    "--target",
    execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
    "--title",
    `winshotx ${version}`,
    "--notes",
    notas,
  ],
  { stdio: "inherit" },
);
