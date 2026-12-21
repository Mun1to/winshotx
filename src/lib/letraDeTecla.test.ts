import { describe, expect, it } from "vitest";
import { letraDeTecla } from "./letraDeTecla";

/** Issue #29: con el teclado en ruso, los atajos de letra no hacían nada. */
describe("letraDeTecla", () => {
  it("en inglés o en español, la letra que escribe", () => {
    expect(letraDeTecla({ key: "c", code: "KeyC" })).toBe("c");
    expect(letraDeTecla({ key: "S", code: "KeyS" })).toBe("s");
    expect(letraDeTecla({ key: "7", code: "Digit7" })).toBe("7");
  });

  it("en ruso, la letra del sitio de la tecla: la C escribe «с» y es la C", () => {
    expect(letraDeTecla({ key: "с", code: "KeyC" })).toBe("c");
    expect(letraDeTecla({ key: "е", code: "KeyT" })).toBe("t");
    expect(letraDeTecla({ key: "Ч", code: "KeyX" })).toBe("x");
    expect(letraDeTecla({ key: "ы", code: "KeyS" })).toBe("s");
  });

  it("en griego y en hebreo, igual", () => {
    expect(letraDeTecla({ key: "ψ", code: "KeyC" })).toBe("c");
    expect(letraDeTecla({ key: "ב", code: "KeyC" })).toBe("c");
  });

  it("en francés manda lo que dice la tecla, no su sitio: la A está donde la Q inglesa", () => {
    expect(letraDeTecla({ key: "a", code: "KeyQ" })).toBe("a");
    // Las cifras del francés van con Mayús: sin ella, la tecla del 1 escribe «&», y vale como 1.
    expect(letraDeTecla({ key: "&", code: "Digit1" })).toBe("1");
  });

  it("las teclas sin letra vuelven tal cual", () => {
    expect(letraDeTecla({ key: "Escape", code: "Escape" })).toBe("escape");
    expect(letraDeTecla({ key: "Dead", code: "KeyE" })).toBe("dead");
    expect(letraDeTecla({ key: " ", code: "Space" })).toBe(" ");
  });
});
