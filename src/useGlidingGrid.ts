import { useLayoutEffect, useRef } from "react";

type Place = { x: number; y: number; width: number };
const placeOf = (el: HTMLElement): Place => ({ x: el.offsetLeft, y: el.offsetTop, width: el.offsetWidth });

/**
 * When a grid gets room for more or fewer columns (settings sliding in, the
 * window being resized), its cards glide to their new places instead of
 * jumping. `content` changes whenever the grid's cards do.
 */
export function useGlidingGrid(content: unknown) {
  const ref = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const grid = ref.current;
    if (!grid) return;
    const cards = () => [...grid.querySelectorAll<HTMLElement>(".card")];
    const countColumns = () => getComputedStyle(grid).gridTemplateColumns.split(" ").length;
    let columns = countColumns();
    let places = new Map(cards().map((card) => [card, placeOf(card)]));

    const observer = new ResizeObserver(() => {
      const now = countColumns();
      const next = new Map(cards().map((card) => [card, placeOf(card)]));
      if (now !== columns && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
        const top = grid.scrollTop - 200;
        const bottom = top + grid.clientHeight + 400;
        const seen = (p: Place) => p.y > top - p.width && p.y < bottom;
        for (const [card, to] of next) {
          const from = places.get(card);
          if (!from || !(seen(from) || seen(to))) continue;
          // Carry on from wherever an unfinished glide has got to.
          const moving = new DOMMatrix(getComputedStyle(card).transform);
          card.getAnimations().forEach((a) => a.id === "glide" && a.cancel());
          const [x, y] = [from.x + moving.e - to.x, from.y + moving.f - to.y];
          const scale = (from.width * moving.a) / to.width;
          card.animate([{ transform: `translate(${x}px, ${y}px) scale(${scale})` }, { transform: "none" }], {
            id: "glide",
            duration: 380,
            easing: "cubic-bezier(0.3, 0.7, 0.2, 1)",
          });
        }
      }
      columns = now;
      places = next;
    });
    observer.observe(grid);
    return () => observer.disconnect();
  }, [content]);
  return ref;
}
