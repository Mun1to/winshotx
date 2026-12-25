import { Component, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { apuntarDeLaCaptura } from "../../lib/ipc";
import { EVENTS } from "../../lib/types";
import { BootScreen } from "./BootScreen";

/**
 * Si la pantalla de captura se rompe, se dice y se puede salir, y la captura siguiente vuelve a
 * montarla.
 *
 * Sin esto, un error al pintar hace que React quite la página entera. Lo que queda es el fondo
 * negro a pantalla completa, sin Escape, y como la ventana se reutiliza, así en cada captura
 * hasta reiniciar la app (25-dic-2026, trampa 60).
 */
export class RedDelOverlay extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null };
  private quitar: Promise<() => void> | null = null;

  static getDerivedStateFromError(error: unknown) {
    return { error: String(error) };
  }

  componentDidCatch(error: unknown) {
    // Si se rompe con la ventana aparcada, entre captura y captura, el cartel no lo ve nadie.
    apuntarDeLaCaptura(`${getCurrentWindow().label}: ${String(error)}`);
  }

  componentDidMount() {
    // Montada otra vez pide ella sola la captura en marcha (`overlay_bootstrap`). Con `target`,
    // como todo lo del overlay: sin él se oye también lo que va a las otras pantallas.
    this.quitar = listen(
      EVENTS.overlayShow,
      () => {
        if (this.state.error !== null) this.setState({ error: null });
      },
      { target: getCurrentWindow().label },
    );
  }

  componentWillUnmount() {
    void this.quitar?.then((fn) => fn());
  }

  render() {
    if (this.state.error !== null) return <BootScreen error={this.state.error} generacion={null} />;
    return this.props.children;
  }
}
