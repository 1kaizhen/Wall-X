import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { api, isUhd, resolutionLabel, type FitMode, type Settings, type Snapshot } from "./api";
import { Icon } from "./Icon";
import { Thumbnail } from "./Thumbnail";

const INTERVALS: { label: string; minutes: number }[] = [
  { label: "Never", minutes: 0 },
  { label: "5 min", minutes: 5 },
  { label: "15 min", minutes: 15 },
  { label: "30 min", minutes: 30 },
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

const isMac = navigator.userAgent.includes("Mac");
const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
const stem = (name: string) => name.replace(/\.[^.]+$/, "");

export default function App() {
  const [state, setState] = useState<Snapshot | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => api.getState().then(setState), []);

  useEffect(() => {
    refresh();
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

  const filters = useMemo(() => {
    const all = state?.items ?? [];
    const list: { key: Filter; label: string }[] = [{ key: "all", label: "All" }];
    if (all.some(isUhd)) list.push({ key: "uhd", label: "4K+" });
    if (all.some((i) => i.kind === "video")) list.push({ key: "live", label: "Live" });
    return list;
  }, [state]);

  // A filter whose items all went away falls back to everything.
  const activeFilter = filters.some((f) => f.key === filter) ? filter : "all";

  const items = useMemo(() => {
    const all = state?.items ?? [];
    if (activeFilter === "uhd") return all.filter(isUhd);
    if (activeFilter === "live") return all.filter((i) => i.kind === "video");
    return all;
  }, [state, activeFilter]);

  const addFolder = () =>
    run("add", async () => {
      const picked = await open({ directory: true, multiple: false, title: "Choose a wallpaper folder" });
      if (typeof picked === "string") setState(await api.addFolder(picked));
    });

  if (!state) return <div className="loading" />;

  const current = state.items.find((i) => i.path === state.current);
  const hasItems = state.items.length > 0;
  const meta = current
    ? [
        current.kind === "video" ? "Live" : null,
        current.width > 0 ? `${current.width} × ${current.height}` : null,
        state.paused ? "Paused" : null,
      ].filter(Boolean)
    : [];

  return (
    <div className={`app${isMac ? " mac" : ""}`}>
      <header className="toolbar" data-tauri-drag-region>
        <div className="now" data-tauri-drag-region>
          <strong data-tauri-drag-region>{current ? stem(current.name) : "Wall-X"}</strong>
          {meta.length > 0 && (
            <span className="meta" data-tauri-drag-region>
              {meta.join(" · ")}
            </span>
          )}
        </div>

        {filters.length > 1 && (
          <Segmented
            label="Show"
            value={activeFilter}
            options={filters.map((f) => ({ value: f.key, label: f.label }))}
            onChange={setFilter}
          />
        )}

        <div className="tools">
          <button
            className="icon-btn"
            aria-label={state.paused ? "Resume wallpaper" : "Pause wallpaper"}
            title={state.paused ? "Resume" : "Pause"}
            disabled={!hasItems}
            onClick={() => run("pause", async () => setState(await api.setPaused(!state.paused)))}
          >
            <Icon name={state.paused ? "play" : "pause"} size={14} />
          </button>
          <div className="anchor">
            <button
              className="icon-btn"
              aria-label="Settings"
              title="Settings"
              aria-expanded={settingsOpen}
              aria-controls="settings"
              onClick={() => setSettingsOpen((o) => !o)}
            >
              <Icon name="sliders" />
            </button>
            {settingsOpen && (
              <SettingsPanel
                state={state}
                busy={busy}
                setState={setState}
                run={run}
                addFolder={addFolder}
                onClose={() => setSettingsOpen(false)}
              />
            )}
          </div>
          <button
            className="primary"
            disabled={!hasItems || busy === "next"}
            onClick={() => run("next", api.next)}
          >
            <Icon name="next" size={13} />
            Next
          </button>
        </div>
      </header>

      {hasItems ? (
        <main className="grid">
          {items.map((item) => {
            const res = resolutionLabel(item.width, item.height);
            const active = item.path === state.current;
            return (
              <button
                key={item.path}
                className={`card${active ? " active" : ""}`}
                aria-current={active || undefined}
                aria-label={`Set ${item.name}`}
                onClick={() => run("set", () => api.setWallpaper(item.path))}
              >
                <Thumbnail path={item.path} alt="" />
                {(item.kind === "video" || res) && (
                  <span className="tags">
                    {item.kind === "video" && (
                      <span className="tag live">
                        <i />
                        Live
                      </span>
                    )}
                    {res && <span className="tag">{res}</span>}
                  </span>
                )}
                <span className="name">{stem(item.name)}</span>
              </button>
            );
          })}
        </main>
      ) : (
        <main className="empty">
          <h1>Add a folder of wallpapers</h1>
          <p>Images and MP4 or MOV videos, up to 8K.</p>
          <button className="primary" onClick={addFolder} disabled={busy === "add"}>
            <Icon name="folder" size={14} />
            Choose folder
          </button>
        </main>
      )}

      {error && (
        <div className="toast" role="alert">
          <span>{error}</span>
          <button className="icon-btn small" aria-label="Dismiss" onClick={() => setError(null)}>
            <Icon name="close" size={13} />
          </button>
        </div>
      )}
    </div>
  );
}

function SettingsPanel(props: {
  state: Snapshot;
  busy: string | null;
  setState: (s: Snapshot) => void;
  run: (label: string, task: () => Promise<unknown>) => Promise<void>;
  addFolder: () => void;
  onClose: () => void;
}) {
  const { state, busy, setState, run, addFolder, onClose } = props;
  const ref = useRef<HTMLDivElement>(null);
  const [autostart, setAutostart] = useState(false);

  useEffect(() => {
    isEnabled().then(setAutostart).catch(() => {});
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    const onDown = (e: PointerEvent) => {
      const anchor = ref.current?.parentElement;
      if (anchor && !anchor.contains(e.target as Node)) onClose();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDown);
    };
  }, [onClose]);

  const update = (patch: Partial<Settings>) => {
    const settings = { ...state.settings, ...patch };
    setState({ ...state, settings });
    run("settings", async () => setState(await api.updateSettings(settings)));
  };

  const toggleAutostart = (on: boolean) =>
    run("autostart", async () => {
      await (on ? enable() : disable());
      setAutostart(await isEnabled());
    });

  return (
    <div className="panel" id="settings" ref={ref} aria-label="Settings" role="group">
      <div className="rows">
        <label className="row">
          <span>Change every</span>
          <select
            value={state.settings.intervalMinutes}
            onChange={(e) => update({ intervalMinutes: Number(e.target.value) })}
          >
            {INTERVALS.map((i) => (
              <option key={i.minutes} value={i.minutes}>
                {i.label}
              </option>
            ))}
          </select>
        </label>
        <Switch label="Shuffle" checked={state.settings.shuffle} onChange={(shuffle) => update({ shuffle })} />
        <Switch
          label="Pause on battery"
          checked={state.settings.pauseOnBattery}
          onChange={(pauseOnBattery) => update({ pauseOnBattery })}
        />
        <Switch label="Open at login" checked={autostart} onChange={toggleAutostart} />
      </div>

      <div className="rows">
        <div className="row">
          <span>Fit</span>
        </div>
        <Segmented
          label="Fit"
          value={state.settings.fit}
          options={FITS}
          onChange={(fit) => update({ fit })}
          wide
        />
      </div>

      <div className="rows">
        <div className="row">
          <span>Folders</span>
          {state.folders.length > 0 && (
            <button
              className="icon-btn small"
              aria-label="Rescan folders"
              title="Rescan"
              disabled={busy === "rescan"}
              onClick={() => run("rescan", async () => setState(await api.rescan()))}
            >
              <span className={busy === "rescan" ? "spin" : undefined}>
                <Icon name="refresh" size={13} />
              </span>
            </button>
          )}
        </div>
        <ul className="folders">
          {state.folders.map((f) => (
            <li key={f} title={f}>
              <Icon name="folder" size={14} />
              <span>{folderName(f)}</span>
              <button
                className="icon-btn small"
                aria-label={`Remove ${folderName(f)}`}
                onClick={() => run("remove", async () => setState(await api.removeFolder(f)))}
              >
                <Icon name="close" size={12} />
              </button>
            </li>
          ))}
        </ul>
        <button className="add" onClick={addFolder} disabled={busy === "add"}>
          <Icon name="plus" size={14} />
          Add folder
        </button>
      </div>
    </div>
  );
}

function Segmented<T extends string>(props: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  wide?: boolean;
}) {
  const index = Math.max(
    0,
    props.options.findIndex((o) => o.value === props.value),
  );
  const name = `seg-${props.label.toLowerCase()}`;
  return (
    <div
      className={`segmented${props.wide ? " wide" : ""}`}
      role="radiogroup"
      aria-label={props.label}
      style={{ "--n": props.options.length, "--i": index } as React.CSSProperties}
    >
      <span className="knob" aria-hidden="true" />
      {props.options.map((o) => (
        <label key={o.value} className={o.value === props.value ? "on" : undefined}>
          <input
            type="radio"
            name={name}
            value={o.value}
            checked={o.value === props.value}
            onChange={() => props.onChange(o.value)}
          />
          {o.label}
        </label>
      ))}
    </div>
  );
}

function Switch(props: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="row">
      <span>{props.label}</span>
      <input
        className="switch"
        type="checkbox"
        role="switch"
        checked={props.checked}
        onChange={(e) => props.onChange(e.target.checked)}
      />
    </label>
  );
}
