import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { api, isUhd, resolutionLabel, type FitMode, type Settings, type Snapshot } from "./api";
import { Thumbnail } from "./Thumbnail";

const INTERVALS: { label: string; minutes: number }[] = [
  { label: "Never", minutes: 0 },
  { label: "5 minutes", minutes: 5 },
  { label: "15 minutes", minutes: 15 },
  { label: "30 minutes", minutes: 30 },
  { label: "1 hour", minutes: 60 },
  { label: "3 hours", minutes: 180 },
  { label: "6 hours", minutes: 360 },
  { label: "12 hours", minutes: 720 },
  { label: "Day", minutes: 1440 },
];

const FITS: { value: FitMode; label: string }[] = [
  { value: "fill", label: "Fill" },
  { value: "fit", label: "Fit" },
  { value: "stretch", label: "Stretch" },
  { value: "center", label: "Center" },
];

const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

export default function App() {
  const [state, setState] = useState<Snapshot | null>(null);
  const [onlyUhd, setOnlyUhd] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => api.getState().then(setState), []);

  useEffect(() => {
    refresh();
    isEnabled().then(setAutostart).catch(() => {});
    const unlisteners = [
      listen("library-changed", refresh),
      listen<string>("wallpaper-changed", (e) =>
        setState((s) => (s ? { ...s, current: e.payload } : s)),
      ),
    ];
    return () => unlisteners.forEach((p) => p.then((off) => off()));
  }, [refresh]);

  const run = useCallback(async (label: string, task: () => Promise<unknown>) => {
    setBusy(label);
    setError(null);
    try {
      await task();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }, []);

  const images = useMemo(() => {
    const all = state?.images ?? [];
    return onlyUhd ? all.filter(isUhd) : all;
  }, [state, onlyUhd]);

  const uhdCount = useMemo(() => state?.images.filter(isUhd).length ?? 0, [state]);
  const current = state?.images.find((i) => i.path === state.current);

  const addFolder = () =>
    run("add", async () => {
      const picked = await open({ directory: true, multiple: false, title: "Choose a wallpaper folder" });
      if (typeof picked === "string") setState(await api.addFolder(picked));
    });

  const updateSettings = (patch: Partial<Settings>) => {
    if (!state) return;
    const settings = { ...state.settings, ...patch };
    setState({ ...state, settings });
    run("settings", () => api.updateSettings(settings));
  };

  const toggleAutostart = (on: boolean) =>
    run("autostart", async () => {
      await (on ? enable() : disable());
      setAutostart(await isEnabled());
    });

  if (!state) return <div className="loading" />;

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">Wall-X</div>

        <section className="panel">
          <h2>Rotation</h2>
          <label className="field">
            <span>Change every</span>
            <select
              value={state.settings.intervalMinutes}
              onChange={(e) => updateSettings({ intervalMinutes: Number(e.target.value) })}
            >
              {INTERVALS.map((i) => (
                <option key={i.minutes} value={i.minutes}>
                  {i.label}
                </option>
              ))}
            </select>
          </label>
          <Toggle
            label="Shuffle"
            checked={state.settings.shuffle}
            onChange={(shuffle) => updateSettings({ shuffle })}
          />
          <Toggle
            label="Pause on battery"
            hint="Skips scheduled changes when unplugged"
            checked={state.settings.pauseOnBattery}
            onChange={(pauseOnBattery) => updateSettings({ pauseOnBattery })}
          />
        </section>

        <section className="panel">
          <h2>Display</h2>
          <div className="segmented" role="radiogroup" aria-label="Fit">
            {FITS.map((f) => (
              <button
                key={f.value}
                role="radio"
                aria-checked={state.settings.fit === f.value}
                className={state.settings.fit === f.value ? "active" : ""}
                onClick={() => updateSettings({ fit: f.value })}
              >
                {f.label}
              </button>
            ))}
          </div>
          <p className="note">Applies from the next change.</p>
        </section>

        <section className="panel">
          <h2>General</h2>
          <Toggle label="Open at login" checked={autostart} onChange={toggleAutostart} />
        </section>

        <section className="panel folders">
          <div className="panel-head">
            <h2>Folders</h2>
            {state.folders.length > 0 && (
              <button className="link" onClick={() => run("rescan", async () => setState(await api.rescan()))}>
                {busy === "rescan" ? "Scanning…" : "Rescan"}
              </button>
            )}
          </div>
          <ul>
            {state.folders.map((f) => (
              <li key={f} title={f}>
                <span>{folderName(f)}</span>
                <button
                  className="remove"
                  aria-label={`Remove ${folderName(f)}`}
                  onClick={() => run("remove", async () => setState(await api.removeFolder(f)))}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
          <button className="secondary" onClick={addFolder} disabled={busy === "add"}>
            Add folder
          </button>
        </section>
      </aside>

      <main className="main">
        <header className="topbar">
          <div className="now">
            <span className="eyebrow">Current wallpaper</span>
            <strong>{current?.name ?? "None set by Wall-X"}</strong>
            {current && (
              <span className="meta">
                {current.width} × {current.height}
              </span>
            )}
          </div>
          <div className="actions">
            <div className="filter" role="tablist">
              <button role="tab" aria-selected={!onlyUhd} className={!onlyUhd ? "active" : ""} onClick={() => setOnlyUhd(false)}>
                All <span>{state.images.length}</span>
              </button>
              <button role="tab" aria-selected={onlyUhd} className={onlyUhd ? "active" : ""} onClick={() => setOnlyUhd(true)}>
                4K+ <span>{uhdCount}</span>
              </button>
            </div>
            <button
              className="primary"
              disabled={!state.images.length || busy === "next"}
              onClick={() => run("next", api.next)}
            >
              {busy === "next" ? "Changing…" : "Next wallpaper"}
            </button>
          </div>
        </header>

        {error && (
          <div className="error" role="alert">
            {error}
            <button className="link" onClick={() => setError(null)}>
              Dismiss
            </button>
          </div>
        )}

        {state.images.length === 0 ? (
          <div className="empty">
            <h1>Add your wallpapers</h1>
            <p>
              Pick a folder of images. Wall-X reads JPG, PNG, WebP and BMP at any resolution, including 4K and
              above, and sets them at full quality.
            </p>
            <button className="primary" onClick={addFolder}>
              Add folder
            </button>
          </div>
        ) : (
          <div className="grid">
            {images.map((img) => {
              const badge = resolutionLabel(img.width, img.height);
              const active = img.path === state.current;
              return (
                <button
                  key={img.path}
                  className={`card${active ? " active" : ""}`}
                  title={`${img.name} — ${img.width} × ${img.height}`}
                  onClick={() => run("set", () => api.setWallpaper(img.path))}
                >
                  <Thumbnail path={img.path} alt={img.name} />
                  {badge && <span className="badge">{badge}</span>}
                  <span className="caption">{img.name}</span>
                </button>
              );
            })}
          </div>
        )}
      </main>
    </div>
  );
}

function Toggle(props: { label: string; hint?: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="toggle">
      <span>
        {props.label}
        {props.hint && <small>{props.hint}</small>}
      </span>
      <input type="checkbox" role="switch" checked={props.checked} onChange={(e) => props.onChange(e.target.checked)} />
    </label>
  );
}
