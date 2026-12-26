import { useLayoutEffect, useRef } from "react";

/**
 * Keeps a `.glider` behind the checked option of a radio group. Its leading
 * edge moves faster than its trailing one (see `styles.css`), so it stretches.
 */
export function useGlider<T extends HTMLElement>(value: string) {
  const ref = useRef<T>(null);
  useLayoutEffect(() => {
    const group = ref.current;
    if (!group) return;
    const place = (glide: boolean) => {
      const option = group.querySelector<HTMLElement>("label:has(:checked)");
      const glider = group.querySelector<HTMLElement>(".glider");
      if (!option || !glider) return;
      const left = option.offsetLeft;
      const right = group.clientWidth - left - option.offsetWidth;
      if (glide && glider.style.left) {
        glider.dataset.glide = left >= parseFloat(glider.style.left) ? "right" : "left";
      } else {
        delete glider.dataset.glide;
      }
      glider.style.left = `${left}px`;
      glider.style.right = `${right}px`;
      glider.style.top = `${option.offsetTop}px`;
      glider.style.height = `${option.offsetHeight}px`;
    };
    place(true);
    // The options move when the panel is resized; follow them without gliding.
    let first = true;
    const observer = new ResizeObserver(() => {
      if (!first) place(false);
      first = false;
    });
    observer.observe(group);
    return () => observer.disconnect();
  }, [value]);
  return ref;
}
