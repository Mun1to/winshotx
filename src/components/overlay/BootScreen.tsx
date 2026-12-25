import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertTriangle } from "lucide-react";
import { cancelCapture } from "../../lib/ipc";
import { useT } from "../../lib/i18n";

/** Segundos que el overlay puede estar sin fondo antes de quitarse de en medio. */
const RESCATE_MS = 8000;

/** Cierra el overlay por las dos vias: la limpia y, si falla, la de la propia ventana. */
async function salir() {
  try {
    await cancelCapture();
  } catch {
    await getCurrentWindow().close();
  }
}

/**
 * Lo que se ve mientras el fondo congelado todavia no esta, y lo que se ve si no
 * llega nunca. El overlay ocupa la pantalla entera y es opaco: dejarlo en negro
 * mudo equivale a secuestrar el escritorio, asi que aqui siempre hay un texto,
 * una salida a mano y un cierre automatico de rescate.
 *
 * `generacion` es la captura que esta ventana tiene entre manos (`OverlayPayload.generation`),
 * o `null` si no tiene ninguna. El rescate solo corre con una, y cuenta desde que llega. Las
 * ventanas del overlay se crean al arrancar la app, sin captura, y esta pantalla es lo que
 * pintan mientras tanto: con el plazo contado desde que nacian, a los 8 segundos de arrancar
 * se cerraba lo que hubiera, y una primera captura pedida justo entonces no se abria, sin
 * ningun error (medido en X11 el 19 de noviembre de 2026).
 *
 * Una ventana que se ensenna SIN captura (no le llego, o el navegador se quedo colgado) no la
 * puede rescatar esta pantalla, que no sabe si esta a la vista: la cierra Rust, que es quien la
 * ensenno (`RESCATE` en `windows_mgr.rs`).
 */
export function BootScreen({
  error,
  generacion,
}: {
  error: string | null;
  generacion: number | null;
}) {
  const t = useT();
  useEffect(() => {
    if (generacion === null) return;
    const rescate = window.setTimeout(() => void salir(), RESCATE_MS);
    return () => window.clearTimeout(rescate);
  }, [generacion]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void salir();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-[#111113]">
      {error ? (
        <>
          <div className="flex max-w-xl items-start gap-2.5 rounded-xl border border-red-500/30 bg-red-950/60 px-4 py-3 text-sm text-red-200">
            <AlertTriangle className="mt-0.5 size-4 shrink-0" />
            <span>
              <span className="block font-medium">{t("No se ha podido preparar la captura")}</span>
              <span className="mt-1 block text-xs">{t("Pulsa Esc y vuelve a capturar.")}</span>
              <span className="mt-1 block text-xs break-words text-red-300/90">{error}</span>
            </span>
          </div>
          <button
            type="button"
            onClick={() => void salir()}
            className="rounded-lg border border-white/15 px-4 py-1.5 text-xs text-neutral-300 transition-colors hover:bg-white/10 hover:text-white"
          >
            {t("Cerrar (Esc)")}
          </button>
        </>
      ) : (
        <>
          {/* Sin captura no gira: aparcada no la ve nadie, y girando pinta a 60 por segundo. */}
          <span
            className={`size-5 rounded-full border-2 border-white/15 border-t-white/70 ${generacion === null ? "" : "animate-spin"}`}
          />
          <span className="text-xs text-neutral-400">{t("Preparando la captura… · Esc para salir")}</span>
        </>
      )}
    </div>
  );
}
