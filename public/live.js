// Plays the live wallpaper. Rust sets window.__WALLX_LIVE before this runs
// and calls window.__wallx.setPaused() when the desktop is hidden.
(() => {
  const config = window.__WALLX_LIVE || {};
  const video = document.getElementById("v");
  video.style.objectFit = config.fit || "cover";
  video.src = config.src || "";
  window.__wallx = {
    setPaused(paused) {
      if (paused) video.pause();
      else video.play().catch(() => {});
    },
  };
})();
