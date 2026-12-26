import { useEffect, useRef, useState } from "react";
import { thumbnailUrl } from "./api";

/** Requests its thumbnail only once it scrolls near the viewport. */
export function Thumbnail({ path, alt }: { path: string; alt: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let cancelled = false;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries[0]?.isIntersecting) return;
        observer.disconnect();
        thumbnailUrl(path)
          .then((url) => !cancelled && setSrc(url))
          .catch(() => !cancelled && setFailed(true));
      },
      { rootMargin: "300px" },
    );
    observer.observe(el);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [path]);

  return (
    <div ref={ref} className="thumb">
      {src ? (
        <img src={src} alt={alt} draggable={false} decoding="async" />
      ) : (
        <span className="thumb-placeholder">{failed ? "No preview" : ""}</span>
      )}
    </div>
  );
}
