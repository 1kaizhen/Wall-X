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

type Filter = "all" | "uhd" | "live";

const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

export default function App() {
  const [state, setState] = useState<Snapshot | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [autostart, setAutostart] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => api.getState().then(setState), []);

  useEffect(() => {
    refresh();
    isEnabled().then(setAutostart).catch(() => {});
    const unlisteners = [
      listen("library-changed", refresh),
      listen<boolean>("pause-changed", (e) => setState((s) => (s ? { ...s, paused: e.payload } : s))),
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

  const counts = useMemo(() => {
    const all = state?.items ?? [];
    return {
      all: all.length,
      uhd: all.filter(isUhd).length,
      live: all.filter((i) => i.kind === "video").length,
    };
  }, [state]);

  const items = useMemo(() => {
    const all = state?.items ?? [];
    if (filter === "uhd") return all.filter(isUhd);
    if (filter === "live") return all.filter((i) => i.kind === "video");
    return all;
  }, [state, filter]);

  const current = state?.items.find((i) => i.path === state.current);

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
            <span className="eyebrow">
              {current?.kind === "video" ? "Live wallpaper" : "Current wallpaper"}
              {state.paused && " · Paused"}
            </span>
            <strong>{current?.name ?? "None set by Wall-X"}</strong>
            {current && current.width > 0 && (
              <span className="meta">
                {current.width} × {current.height}
              </span>
            )}
          </div>
          <div className="actions">
            <div className="filter" role="tablist">
              {(
                [
                  ["all", "All"],
                  ["uhd", "4K+"],
                  ["live", "Live"],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  role="tab"
                  aria-selected={filter === key}
                  className={filter === key ? "active" : ""}
                  onClick={() => setFilter(key)}
                >
                  {label} <span>{counts[key]}</span>
                </button>
              ))}
            </div>
            <button
              className="secondary"
              aria-pressed={state.paused}
              disabled={!state.items.length}
              onClick={() => run("pause", async () => setState(await api.setPaused(!state.paused)))}
            >
              {state.paused ? "Resume" : "Pause"}
            </button>
            <button
              className="primary"
              disabled={!state.items.length || busy === "next"}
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

        {state.items.length === 0 ? (
          <div className="empty">
            <h1>Add your wallpapers</h1>
            <p>
              Pick a folder of images or videos. Wall-X sets JPG, PNG, WebP and BMP images at full quality, and
              plays MP4 and MOV videos as live wallpapers, including 4K and above.
            </p>
            <button className="primary" onClick={addFolder}>
              Add folder
            </button>
          </div>
        ) : (
          <div className="grid">
            {items.map((item) => {
              const badge = resolutionLabel(item.width, item.height);
              const active = item.path === state.current;
              const size = item.width > 0 ? ` — ${item.width} × ${item.height}` : "";
              return (
                <button
                  key={item.path}
                  className={`card${active ? " active" : ""}`}
                  title={`${item.name}${size}`}
                  onClick={() => run("set", () => api.setWallpaper(item.path))}
                >
                  <Thumbnail path={item.path} alt={item.name} />
                  <span className="badges">
                    {item.kind === "video" && <span className="badge live">Live</span>}
                    {badge && <span className="badge">{badge}</span>}
                  </span>
                  <span className="caption">{item.name}</span>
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
