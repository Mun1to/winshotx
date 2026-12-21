/**
 * Lo que dice Ajustes que puede ocupar el anillo tiene que ser lo mismo que el tope que aplica
 * Rust: `buffer::bytes_max` en QOI y `anillo_video::bytes_max` en vídeo (issue #28). Los números
 * de aquí son los de las pruebas de Rust (`el_techo_es_el_pico_por_los_segundos_mas_un_trozo`):
 * si uno cambia sin el otro, Ajustes promete un número que no es.
 */
import { describe, expect, it } from "vitest";
import { loQuePuedeOcupar } from "./Apartados";

describe("lo que puede ocupar el anillo", () => {
  it("en vídeo es el pico por los segundos más el trozo abierto, como en Rust", () => {
    // 1080p a 60: 24,9 Mbps de pico, 30 s + 5 del trozo que se está escribiendo.
    expect(loQuePuedeOcupar(30, 60, 1920, 1080, true)).toBe((24_883_200 / 8) * 35);
    // Unos 104 MB, frente a los 3,9 GB de QOI con lo mismo.
    expect(loQuePuedeOcupar(30, 60, 1920, 1080, false)).toBeGreaterThan(3.8 * 1024 ** 3);
    // El 4K a 60 no pasa del pico máximo (60 Mbps) y una ventana diminuta no baja de la media mínima.
    expect(loQuePuedeOcupar(30, 60, 3840, 2160, true)).toBe((60_000_000 / 8) * 35);
    expect(loQuePuedeOcupar(15, 15, 320, 240, true)).toBe((4_000_000 / 8) * 20);
  });

  it("sin vídeo sigue siendo el peor caso de QOI, con su tope de 4 GB", () => {
    expect(loQuePuedeOcupar(120, 60, 3840, 2160)).toBe(4 * 1024 ** 3);
  });
});
