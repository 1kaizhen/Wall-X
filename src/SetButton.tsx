import { useEffect, useRef, useState } from "react";
import { Thumbnail } from "./Thumbnail";

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
/** How long the picture fills the button at least, and how long "Done" stays. */
const FILL = 420;
const DONE = 1400;
/** Ends just after `land` in `styles.css`. */
const FLIGHT = 380;

/** Sends a copy of a gallery picture into the button, in a slight curve. */
export function flyToButton(card: HTMLElement) {
  const image = card.querySelector("img");
  const button = document.querySelector<HTMLElement>(".set");
  if (!image || !button || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  document.querySelector(".flyer")?.remove();

  const from = image.getBoundingClientRect();
  // Where the small picture rests, even if it is still closing right now.
  const box = button.getBoundingClientRect();
  const width = 46;
  const height = (width * from.height) / from.width;
  const to = { left: box.right - 4 - width, top: box.top + (box.height - height) / 2 };
  const flyer = document.createElement("div");
  flyer.className = "flyer";
  flyer.style.cssText = `left:${from.left}px;top:${from.top}px;width:${from.width}px;height:${from.height}px`;
  const copy = image.cloneNode() as HTMLImageElement;
  copy.alt = "";
  copy.decoding = "sync";
  flyer.append(copy);
  document.body.append(flyer);

  // Sideways and upwards run at different paces, which bends the path.
  flyer.animate([{ transform: "none" }, { transform: `translateX(${to.left - from.left}px)` }], {
    duration: FLIGHT,
    easing: "cubic-bezier(0.5, 0, 0.3, 1)",
    fill: "forwards",
  });
  const scale = width / from.width;
  copy
    .animate(
      [
        { transform: "none", borderRadius: "14px" },
        { transform: `translateY(${to.top - from.top}px) scale(${scale})`, borderRadius: `${7 / scale}px` },
      ],
      { duration: FLIGHT, easing: "cubic-bezier(0.25, 0.7, 0.3, 1)", fill: "forwards" },
    )
    // The button shows the same picture in the same place by now.
    .finished.then(() => wait(60))
    .then(() => flyer.remove(), () => flyer.remove());
}

function Label() {
  return (
    <span className="set-label">
      <span>
        Set <span className="wide-only">wallpaper</span>
      </span>
      <span>
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
          <path d="M3 8.6 6.4 12 13 4.6" pathLength="1" />
        </svg>
        Done
      </span>
    </span>
  );
}

/**
 * Holds the picked wallpaper; only a click here sets it. Pointing at it opens
 * the picture up to the whole button, and "Done" confirms the change.
 */
export function SetButton(props: {
  /** The picked wallpaper, or the current one when nothing is picked. */
  path: string | null;
  /** False when `path` is already the wallpaper. */
  ready: boolean;
  /** Resolves to whether it worked. */
  onSet: (path: string) => Promise<boolean>;
}) {
  const { path, ready, onSet } = props;
  const [phase, setPhase] = useState<{ name: "setting" | "done"; path: string } | null>(null);
  // Stays underneath until the newly picked picture has landed.
  const [under, setUnder] = useState(path);
  const mounted = useRef(true);
  const locked = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const set = async () => {
    if (locked.current || !ready || !path) return;
    locked.current = true;
    setPhase({ name: "setting", path });
    const [worked] = await Promise.all([onSet(path), wait(FILL)]);
    locked.current = false;
    if (!mounted.current) return;
    if (!worked) return setPhase(null);
    const done = { name: "done", path } as const;
    setPhase(done);
    await wait(DONE);
    if (mounted.current) setPhase((now) => (now === done ? null : now));
  };

  const setting = phase?.name === "setting";
  // Picking another one ends "Done" early.
  const done = phase?.name === "done" && phase.path === path;
  const picture = setting ? phase.path : path;
  return (
    <>
      <button
        className={`set${setting || done ? " open" : ""}${done ? " done" : ""}`}
        aria-label="Set wallpaper"
        aria-busy={setting}
        // Not `disabled`, which would drop keyboard focus after each change.
        aria-disabled={!ready && !setting && !done}
        title={ready || setting || done ? undefined : "Choose a wallpaper below first"}
        onClick={set}
      >
        <Label />
        <span className="set-pic">
          <span className="set-photo">
            {under && under !== picture && <Thumbnail key={`under ${under}`} path={under} alt="" />}
            {picture && (
              <span key={picture} className="set-new" onAnimationEnd={() => setUnder(picture)}>
                <Thumbnail path={picture} alt="" />
              </span>
            )}
          </span>
          {/* In white, so the edge of the picture recolours each letter as it passes. */}
          <Label />
        </span>
      </button>
      <span className="sr-only" role="status">
        {done ? "Wallpaper set" : ""}
      </span>
    </>
  );
}
