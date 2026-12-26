import { useRef, useState } from "react";

/** A size in pixels that stays within limits and is remembered between launches. */
export function useSavedSize(key: string, limits: { min: number; initial: number; max: number }) {
  const clamp = (size: number) => Math.round(Math.min(limits.max, Math.max(limits.min, size)));
  const [size, setSize] = useState(() => clamp(Number(localStorage.getItem(key)) || limits.initial));
  const resize = (to: number) => {
    const next = clamp(to);
    setSize(next);
    localStorage.setItem(key, String(next));
  };
  return { ...limits, size, resize };
}

/** A drag handle on an area's left edge. Arrow keys work too; double-click resets. */
export function Resizer(props: {
  label: string;
  area: ReturnType<typeof useSavedSize>;
  /** The size on screen, which a small window can hold below the chosen one. */
  measure: () => number;
}) {
  const { label, area, measure } = props;
  const grab = useRef<{ x: number; size: number } | null>(null);

  return (
    <div
      className="resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={area.min}
      aria-valuemax={area.max}
      aria-valuenow={area.size}
      tabIndex={0}
      title="Drag to resize, double-click to reset"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        grab.current = { x: e.clientX, size: measure() };
        document.documentElement.dataset.resizing = "";
      }}
      onPointerMove={(e) => {
        if (grab.current) area.resize(grab.current.size + grab.current.x - e.clientX);
      }}
      onLostPointerCapture={() => {
        grab.current = null;
        delete document.documentElement.dataset.resizing;
      }}
      onDoubleClick={() => area.resize(area.initial)}
      onKeyDown={(e) => {
        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
        e.preventDefault();
        area.resize(measure() + (e.key === "ArrowLeft" ? 16 : -16));
      }}
    />
  );
}
