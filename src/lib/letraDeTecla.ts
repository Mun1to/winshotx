/**
 * La letra o la cifra de una tecla pulsada, en minúscula, sea cual sea el idioma del teclado.
 *
 * `e.key` es lo que escribe la tecla, y con el teclado en ruso la C escribe «с»: `Ctrl+C`, la T del
 * texto o la X de la proporción no hacían nada (issue #29, gothprince, 20-dic-2026). Pasa con
 * cualquier teclado que no escribe letras latinas (ruso, griego, hebreo, árabe...).
 *
 * Por eso: si la tecla escribe una letra latina o una cifra, manda eso, como hasta ahora, y así en
 * un teclado francés la A sigue siendo la tecla que dice A. Si escribe otra cosa, manda el sitio de
 * la tecla (`e.code`, que es el del teclado inglés: `KeyC`, `Digit1`), que es lo que hacen los
 * atajos de cualquier navegador o programa con esos teclados. Las teclas sin letra (Escape, las
 * flechas, Supr) vuelven tal cual, en minúscula.
 */
export function letraDeTecla(e: Pick<KeyboardEvent, "key" | "code">): string {
  const escrita = e.key.toLowerCase();
  if (/^[a-z0-9]$/.test(escrita)) return escrita;
  const sitio = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code ?? "");
  if (sitio && e.key.length === 1) return (sitio[1] ?? sitio[2]).toLowerCase();
  return escrita;
}
