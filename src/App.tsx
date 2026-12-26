import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { api, resolutionLabel, type FitMode, type Settings, type Snapshot, type Theme } from "./api";
import { Icon } from "./Icon";
import { Resizer, useSavedSize } from "./Resizer";
import { flyToButton, SetButton } from "./SetButton";
import { Thumbnail } from "./Thumbnail";
import { useGlider } from "./useGlider";
import { useGlidingGrid } from "./useGlidingGrid";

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

const FITS: { value: FitMode; label: string; hint: string }[] = [
  { value: "fill", label: "Fill", hint: "Covers the screen, crops edges" },
  { value: "fit", label: "Fit", hint: "Whole picture, bars if needed" },
  { value: "stretch", label: "Stretch", hint: "Stretches to cover the screen" },
  { value: "center", label: "Center", hint: "Original size, in the middle" },
];

const THEMES: { value: Theme; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "dim", label: "Dim" },
  { value: "light", label: "White" },
];

/** Settings panel width, in pixels. */
const DRAWER = { min: 236, initial: 270, max: 300 };

type Filter = "all" | "image" | "video";

const FILTERS: { value: Filter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "image", label: "Image" },
  { value: "video", label: "Animated" },
];

const isMac = navigator.userAgent.includes("Mac");
const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
/** Where a folder lives, with the home folder shortened to "~". */
const folderParent = (path: string) =>
  path
    .replace(/[\\/]+[^\\/]+[\\/]*$/, "")
    .replace(/^(\/Users\/[^/]+|[A-Za-z]:\\Users\\[^\\]+)(?=[\\/]|$)/, "~");
const isInside = (file: string, folder: string) => {
  const rest = file.slice(folder.length);
  return file.startsWith(folder) && (/[\\/]$/.test(folder) || /^[\\/]/.test(rest));
};
const countLabel = (n: number) => (n === 0 ? "Empty" : `${n} wallpaper${n === 1 ? "" : "s"}`);

export default function App() {
  const [state, setState] = useState<Snapshot | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [chosenDisplay, setChosenDisplay] = useState<string | null>(null);
  /** Clicked in the gallery, but not set until the button is pressed. */
  const [picked, setPicked] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const settingsButton = useRef<HTMLButtonElement>(null);
  const closeSettings = useCallback(() => {
    setSettingsOpen(false);
    settingsButton.current?.focus({ preventScroll: true });
  }, []);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => api.getState().then(setState), []);

  useEffect(() => {
    refresh();
    const unlisteners = [
      listen("library-changed", refresh),
      listen<boolean>("pause-changed", (e) => setState((s) => (s ? { ...s, paused: e.payload } : s))),
      listen("wallpaper-changed", refresh),
      listen("displays-changed", refresh),
    ];
    return () => unlisteners.forEach((p) => p.then((off) => off()));
  }, [refresh]);

  const theme = state?.settings.theme;
  useEffect(() => {
    if (theme) document.documentElement.dataset.theme = theme;
  }, [theme]);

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

  const items = useMemo(() => {
    const all = state?.items ?? [];
    return filter === "all" ? all : all.filter((i) => i.kind === filter);
  }, [state, filter]);

  const grid = useGlidingGrid(items);

  const addFolder = () =>
    run("add", async () => {
      const picked = await open({ directory: true, multiple: false, title: "Choose a wallpaper folder" });
      if (typeof picked === "string") setState(await api.addFolder(picked));
    });

  if (!state) return <div className="loading" />;

  const hasItems = state.items.length > 0;
  // A display that was unplugged can no longer be the one clicks go to.
  const several = state.displays.length > 1;
  const target = several && state.displays.some((d) => d.id === chosenDisplay) ? chosenDisplay : null;
  const targets = state.displays.filter((d) => target === null || d.id === target);
  const shown = new Set(targets.map((d) => d.wallpaper));
  // A picked file may since have left the library.
  const pick = state.items.some((i) => i.path === picked) ? picked : null;
  const selected = pick ?? targets.find((d) => d.wallpaper)?.wallpaper ?? null;
  const ready = pick !== null && targets.some((d) => d.wallpaper !== pick);

  const setWallpaper = async (path: string) => {
    let worked = false;
    await run("set", async () => {
      await api.setWallpaper(path, target);
      worked = true;
      setState(await api.getState());
      // From here on the selection follows the wallpaper, unless another was picked meanwhile.
      setPicked((now) => (now === path ? null : now));
    });
    return worked;
  };

  return (
    <div className={`app${isMac ? " mac" : ""}`}>
      <header className="strip" data-tauri-drag-region>
        {hasItems && (
          <Choice className="tabs" name="Show" options={FILTERS} value={filter} onChange={setFilter} />
        )}
        <button
          ref={settingsButton}
          className="text-btn settings-btn"
          aria-expanded={settingsOpen}
          aria-controls="settings"
          onClick={() => setSettingsOpen((o) => !o)}
        >
          <Icon name="settings" size={16} />
          Settings
        </button>
      </header>

      <div className="body">
        <div className="sheet">
          {hasItems ? (
            <>
              <div className="bar">
                {several ? (
                  <div className="displays" role="group" aria-label="Set wallpapers on">
                    <button className="display" aria-pressed={target === null} onClick={() => setChosenDisplay(null)}>
                      All displays
                    </button>
                    {state.displays.map((d) => (
                      <button
                        key={d.id}
                        className="display"
                        aria-pressed={target === d.id}
                        title={`Set wallpapers on ${d.name} only`}
                        onClick={() => setChosenDisplay(d.id)}
                      >
                        <span className="display-face" style={{ aspectRatio: d.width / d.height }}>
                          {d.wallpaper && <Thumbnail key={d.wallpaper} path={d.wallpaper} alt="" />}
                        </span>
                        <span className="display-name">{d.name}</span>
                      </button>
                    ))}
                  </div>
                ) : (
                  <span className="hint">{countLabel(items.length)}</span>
                )}
                <div className="controls">
                  <button
                    className="text-btn"
                    aria-label={state.paused ? "Resume" : "Pause"}
                    onClick={() => run("pause", async () => setState(await api.setPaused(!state.paused)))}
                  >
                    <Icon key={String(state.paused)} name={state.paused ? "play" : "pause"} size={14} />
                    <span className="wide-only">{state.paused ? "Resume" : "Pause"}</span>
                  </button>
                  <SetButton path={selected} ready={ready} onSet={setWallpaper} />
                </div>
              </div>

              <main className="grid" ref={grid}>
                {items.length === 0 && (
                  <p className="none">No {filter === "video" ? "animated wallpapers" : "images"} in your folders.</p>
                )}
                {items.map((item) => {
                  const res = resolutionLabel(item.width, item.height);
                  const showing = shown.has(item.path);
                  const animated = item.kind === "video";
                  return (
                    <button
                      key={item.path}
                      className={`card${item.path === selected ? " selected" : ""}`}
                      aria-pressed={item.path === selected}
                      aria-label={[item.name, animated && "animated", res, showing && "current wallpaper"].filter(Boolean).join(", ")}
                      onClick={(e) => {
                        if (item.path !== selected) flyToButton(e.currentTarget);
                        setPicked(item.path);
                      }}
                    >
                      <Thumbnail path={item.path} alt="" />
                      {(animated || res || showing) && (
                        <span className="caption">
                          {animated && <Icon name="play" size={12} />}
                          {res}
                          {showing && <span className="current">Current</span>}
                        </span>
                      )}
                    </button>
                  );
                })}
              </main>
            </>
          ) : (
            <main className="empty">
              <Icon name="images" size={48} />
              <h1>Add a folder of wallpapers</h1>
              <p>Images and MP4 or MOV videos, up to 8K.</p>
              <button className="primary" onClick={addFolder} disabled={busy === "add"} aria-busy={busy === "add"}>
                Choose folder
              </button>
            </main>
          )}
        </div>

        <SettingsPanel
          open={settingsOpen}
          state={state}
          busy={busy}
          setState={setState}
          run={run}
          addFolder={addFolder}
          onClose={closeSettings}
        />
      </div>

      {error && (
        <div className="toast" role="alert">
          <span>{error}</span>
          <button className="icon-btn" aria-label="Dismiss" onClick={() => setError(null)}>
            <Icon name="close" size={18} />
          </button>
        </div>
      )}
    </div>
  );
}

/** Slides in from the right and pushes the gallery over. */
function SettingsPanel(props: {
  open: boolean;
  state: Snapshot;
  busy: string | null;
  setState: (s: Snapshot) => void;
  run: (label: string, task: () => Promise<unknown>) => Promise<void>;
  addFolder: () => void;
  onClose: () => void;
}) {
  const { open, state, busy, setState, run, addFolder, onClose } = props;
  const [autostart, setAutostart] = useState(false);
  const width = useSavedSize("settings-width", DRAWER);
  const panel = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!open) return;
    isEnabled().then(setAutostart).catch(() => {});
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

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
    <aside
      ref={panel}
      className={`drawer${open ? " open" : ""}`}
      style={{ "--drawer": `${width.size}px` } as React.CSSProperties}
      id="settings"
      aria-label="Settings"
      inert={!open}
    >
      <Resizer label="Settings width" area={width} measure={() => panel.current!.offsetWidth} />
      <div className="drawer-body">
        <header>
          <h2>Settings</h2>
          <button className="text-btn" onClick={onClose}>
            Done
          </button>
        </header>
        <Group title="Rotation">
          <label className="row">
            <RowText label="Change every" />
            <span className="select">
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
              <Icon name="down" size={14} />
            </span>
          </label>
          <Switch
            label="Shuffle"
            hint="Play in random order"
            checked={state.settings.shuffle}
            onChange={(shuffle) => update({ shuffle })}
          />
        </Group>

        <Group title="Fit">
          <Choice className="pills" name="Fit" options={FITS} value={state.settings.fit} onChange={(fit) => update({ fit })} />
          <p className="fit-hint">{FITS.find((f) => f.value === state.settings.fit)?.hint}</p>
        </Group>

        <Group title="Theme">
          <Choice className="pills" name="Theme" options={THEMES} value={state.settings.theme} onChange={(theme) => update({ theme })} />
        </Group>

        <Group title="System">
          <Switch
            label="Open at login"
            hint={`Starts in the ${isMac ? "menu bar" : "system tray"}`}
            checked={autostart}
            onChange={toggleAutostart}
          />
          <Switch
            label="Pause on battery"
            hint="When unplugged"
            checked={state.settings.pauseOnBattery}
            onChange={(pauseOnBattery) => update({ pauseOnBattery })}
          />
        </Group>

        <Group
          title="Folders"
          action={
            state.folders.length > 0 && (
              <button
                className="text-btn"
                title="Look for new files in your folders"
                disabled={busy === "rescan"}
                onClick={() => run("rescan", async () => setState(await api.rescan()))}
              >
                {busy === "rescan" ? "Refreshing…" : "Refresh"}
              </button>
            )
          }
        >
          {state.folders.map((f) => {
            const count = countLabel(state.items.filter((i) => isInside(i.path, f)).length);
            const parent = folderParent(f);
            return (
              <div key={f} className="row" title={f}>
                <RowText label={folderName(f)} hint={parent === "~" ? count : `${count} in ${parent}`} />
                <button
                  className="text-btn"
                  aria-label={`Remove ${folderName(f)}`}
                  title="Remove from Wall-X (files are kept)"
                  disabled={busy === "remove"}
                  onClick={() => run("remove", async () => setState(await api.removeFolder(f)))}
                >
                  Remove
                </button>
              </div>
            );
          })}
          <button className="add" onClick={addFolder} disabled={busy === "add"}>
            Add folder
          </button>
        </Group>
      </div>
    </aside>
  );
}

function Group(props: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="group">
      <div className="group-head">
        <h3>{props.title}</h3>
        {props.action}
      </div>
      {props.children}
    </section>
  );
}

/** A radio group whose highlight glides to the chosen option. */
function Choice<T extends string>(props: {
  className: string;
  name: string;
  options: { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  const { className, name, options, value, onChange } = props;
  const group = useGlider<HTMLDivElement>(value);
  return (
    <div ref={group} className={`choice ${className}`} role="radiogroup" aria-label={name}>
      <span className="glider" aria-hidden="true" />
      {options.map((o) => (
        <label key={o.value}>
          <input type="radio" name={name} value={o.value} checked={o.value === value} onChange={() => onChange(o.value)} />
          <span>{o.label}</span>
        </label>
      ))}
    </div>
  );
}

function RowText({ label, hint }: { label: string; hint?: string }) {
  return (
    <span className="row-text">
      <span>{label}</span>
      {hint && <small>{hint}</small>}
    </span>
  );
}

function Switch(props: { label: string; hint: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="row">
      <RowText label={props.label} hint={props.hint} />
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
