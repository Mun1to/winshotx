import { useState } from "react";

interface Props {
  value: number;
  onChange: (value: number) => void;
  label: string;
  min?: number;
  max?: number;
  suffix?: string;
  disabled?: boolean;
}

export function NumberField({
  value,
  onChange,
  label,
  min = 1,
  max = 99999,
  suffix,
  disabled = false,
}: Props) {
  // Al borrar «20» para escribir «10», reponer el mínimo al instante daría «110».
  // Mientras está vacío se conserva el último valor válido y se recupera al salir.
  const [vacio, setVacio] = useState(false);
  return (
    <label className={`block ${disabled ? "opacity-40" : ""}`}>
      <span className="mb-1.5 block text-[13px] font-medium text-suave">{label}</span>
      <span className="flex items-center rounded-lg border border-linea-fuerte bg-hueco focus-within:border-marca">
        <input
          type="number"
          // La etiqueta esta al lado, dentro del mismo `label`, pero el lector de pantalla
          // llega antes al campo que al texto: sin esto anuncia «campo numerico» a secas.
          aria-label={label}
          value={vacio ? "" : Math.round(value)}
          min={min}
          max={max}
          disabled={disabled}
          onBlur={() => setVacio(false)}
          onChange={(e) => {
            setVacio(e.target.value === "");
            if (e.target.value === "") return;
            const next = Number(e.target.value);
            if (Number.isFinite(next)) onChange(Math.min(max, Math.max(min, next)));
          }}
          className="w-full bg-transparent px-2.5 py-1.5 text-sm tabular-nums text-titulo outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none"
        />
        {suffix && <span className="pr-2.5 text-[12px] text-apagado">{suffix}</span>}
      </span>
    </label>
  );
}
