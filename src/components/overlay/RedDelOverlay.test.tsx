/**
 * La red de la pantalla de captura: rota por dentro, dice qué pasa y deja salir, y la captura
 * siguiente la vuelve a montar. Sin ella se quedaba en negro hasta reiniciar la app.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { RedDelOverlay } from "./RedDelOverlay";
import { aplicarIdioma } from "../../lib/i18n";
import { emite, llamadas } from "../../test/preparar";
import { EVENTS } from "../../lib/types";

it("rota, enseña el error, Escape sale, y la captura siguiente la recupera", async () => {
  aplicarIdioma("es");
  vi.spyOn(console, "error").mockImplementation(() => {});
  let rota = true;
  const Pagina = () => {
    if (rota) throw new Error("se ha roto");
    return <p>la captura</p>;
  };
  render(
    <RedDelOverlay>
      <Pagina />
    </RedDelOverlay>,
  );
  expect(screen.getByText("No se ha podido preparar la captura")).toBeInTheDocument();
  expect(screen.getByText(/se ha roto/)).toBeInTheDocument();
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(llamadas.some((l) => l.comando === "cancel_capture")).toBe(true));

  rota = false;
  emite(EVENTS.overlayShow, {});
  expect(await screen.findByText("la captura")).toBeInTheDocument();
});
