import { useCallback, useEffect, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, PointerEvent } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  BookOpen,
  CheckCircle2,
  FileText,
  FolderOpen,
  FolderPlus,
  Inbox,
  LibraryBig,
  PanelLeft,
  PanelLeftClose,
  PanelsTopLeft,
  Star,
} from "lucide-react";
import {
  cancelJob,
  chooseVault,
  desktop,
  errorMessage,
  getJob,
  jobActive,
  restoreVault,
} from "./native";
import type { Job, LibrarySort, VaultSelection } from "./native";
import { ImportControls, ImportPanel } from "./ImportPanel";
import { LibraryList } from "./LibraryList";
import { useImports } from "./useImports";
import { useLibrary } from "./useLibrary";
import Reader from "./reader/Reader";
import {
  limits,
  loadPreference,
  paneWidth,
  savePreference,
  themes,
} from "./preferences";
import type { Pane, Theme } from "./preferences";

const views = [
  {
    id: "all",
    name: "All articles",
    icon: LibraryBig,
    empty: "No articles yet",
  },
  { id: "inbox", name: "Inbox", icon: Inbox, empty: "Your inbox is empty" },
  {
    id: "reading",
    name: "Reading",
    icon: BookOpen,
    empty: "Nothing in progress",
  },
  {
    id: "completed",
    name: "Completed",
    icon: CheckCircle2,
    empty: "No completed articles",
  },
  { id: "favorites", name: "Favorites", icon: Star, empty: "No favorites yet" },
] as const;

function Divider({
  pane,
  width,
  setWidth,
}: {
  pane: Pane;
  width: number;
  setWidth: (width: number) => void;
}) {
  function start(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    const target = event.currentTarget;
    const startX = event.clientX;
    target.focus();
    target.setPointerCapture(event.pointerId);
    const resize = (move: globalThis.PointerEvent) =>
      setWidth(width + move.clientX - startX);
    target.addEventListener("pointermove", resize);
    target.addEventListener(
      "lostpointercapture",
      () => target.removeEventListener("pointermove", resize),
      { once: true },
    );
  }
  function resizeWithKey(event: KeyboardEvent<HTMLDivElement>) {
    const sizes: Record<string, number> = {
      ArrowLeft: width - 12,
      ArrowRight: width + 12,
      Home: limits[pane].min,
      End: limits[pane].max,
    };
    const next = sizes[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setWidth(next);
  }
  return (
    <div
      className={`divider divider--${pane}`}
      role="separator"
      tabIndex={0}
      aria-label={`Resize ${pane} pane`}
      aria-orientation="vertical"
      aria-valuemin={limits[pane].min}
      aria-valuemax={limits[pane].max}
      aria-valuenow={width}
      onPointerDown={start}
      onKeyDown={resizeWithKey}
    />
  );
}

function scanLabel(job: Job | null) {
  if (!job) return "";
  if (jobActive(job))
    return job.filesFound
      ? `Scanning folder · ${job.filesFound} found`
      : "Scanning folder…";
  if (job.status === "cancelled") return "Scan cancelled";
  if (job.status === "failed") return "The folder could not be scanned";
  const label = `${job.filesFound} Markdown ${job.filesFound === 1 ? "file" : "files"} found`;
  return job.unreadableEntries
    ? `${label} · ${job.unreadableEntries} skipped`
    : label;
}

export default function App() {
  const [selection, setSelection] = useState<VaultSelection | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const locked = useRef(true);
  const [view, setView] = useState<(typeof views)[number]>(views[0]);
  const [theme, setTheme] = useState<Theme>(() =>
    loadPreference(
      "theme",
      "system",
      (value): value is Theme =>
        typeof value === "string" && themes.some((option) => option === value),
    ),
  );
  const [nav, setNav] = useState(() =>
    loadPreference(
      "navigation-visible",
      true,
      (value): value is boolean => typeof value === "boolean",
    ),
  );
  const [list, setList] = useState(() =>
    loadPreference(
      "list-visible",
      true,
      (value): value is boolean => typeof value === "boolean",
    ),
  );
  const [compact, setCompact] = useState(
    () => window.matchMedia("(max-width: 1050px)").matches,
  );
  const [drawer, setDrawer] = useState(false);
  const [navigationWidth, setNavigationWidth] = useState(() =>
    preferredWidth("navigation"),
  );
  const [listWidth, setListWidth] = useState(() => preferredWidth("list"));
  const vault = selection?.vault;
  const job = selection?.job ?? null;
  const activeJobId = jobActive(job) ? job?.id : undefined;
  const [sort, setSort] = useState<LibrarySort>("imported");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [readerFocus, setReaderFocus] = useState(false);
  const [readingRevision, setReadingRevision] = useState(0);
  const restoredVault = useRef<string | null>(null);
  const onError = useCallback(
    (failure: unknown) => setError(errorMessage(failure)),
    [],
  );
  const vaultId = vault?.available ? vault.id : undefined;
  const imports = useImports(vaultId, onError);
  const completedImport =
    imports.report && imports.report.status !== "running"
      ? imports.report.id
      : "";
  const revision = `${activeJobId || job?.status || ""}:${completedImport}:${readingRevision}`;
  const library = useLibrary(vaultId, view.id, sort, revision, onError);
  const focused = Boolean(readerFocus && selectedId && vaultId);
  const showNav = !focused && (compact ? drawer : nav);
  const readingChanged = useCallback(
    () => setReadingRevision((value) => value + 1),
    [],
  );
  const selectArticle = useCallback(
    (id: string | null) => {
      setSelectedId(id);
      if (vaultId) savePreference(`last-article.${vaultId}`, id);
      if (!id) setReaderFocus(false);
    },
    [vaultId],
  );
  const closeArticle = useCallback(() => selectArticle(null), [selectArticle]);

  useEffect(() => {
    const media = window.matchMedia("(max-width: 1050px)");
    function update() {
      setCompact(media.matches);
      setDrawer(false);
    }
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    savePreference("theme", theme);
  }, [theme]);
  useEffect(() => savePreference("navigation-visible", nav), [nav]);
  useEffect(() => savePreference("list-visible", list), [list]);
  useEffect(
    () => savePreference("navigation-width", navigationWidth),
    [navigationWidth],
  );
  useEffect(() => savePreference("list-width", listWidth), [listWidth]);

  const run = useCallback(
    async (action: () => Promise<VaultSelection | null>) => {
      if (locked.current) return;
      locked.current = true;
      setBusy(true);
      setError("");
      try {
        const result = await action();
        if (result) {
          setSelection(result);
          const nextVault = result.vault.available ? result.vault.id : null;
          if (restoredVault.current !== nextVault) {
            restoredVault.current = nextVault;
            setView(views[0]);
            setReaderFocus(false);
            setSelectedId(
              nextVault
                ? loadPreference(
                    `last-article.${nextVault}`,
                    null,
                    (value): value is string | null =>
                      typeof value === "string",
                  )
                : null,
            );
          }
          setDrawer(false);
        }
      } catch (failure) {
        setError(errorMessage(failure));
      } finally {
        locked.current = false;
        setBusy(false);
      }
    },
    [],
  );

  useEffect(() => {
    locked.current = false;
    void run(restoreVault);
    if (!desktop) return;
    const listener = getCurrentWebviewWindow().listen(
      "menu:open-library",
      () => {
        void run(() => chooseVault("open"));
      },
    );
    void listener.catch(console.error);
    return () => {
      void listener.then((unlisten) => unlisten()).catch(console.error);
    };
  }, [run]);

  useEffect(() => {
    if (!activeJobId) return;
    let stopped = false;
    const id = activeJobId;
    let next: number | undefined;
    async function poll() {
      try {
        const update = await getJob(id);
        if (stopped || !update) return;
        setSelection((current) =>
          current?.job?.id === id && jobActive(current.job)
            ? { ...current, job: update }
            : current,
        );
        if (jobActive(update)) next = window.setTimeout(poll, 250);
      } catch (failure) {
        if (!stopped) setError(errorMessage(failure));
      }
    }
    next = window.setTimeout(poll, 250);
    return () => {
      stopped = true;
      window.clearTimeout(next);
    };
  }, [activeJobId]);

  async function stopScan() {
    if (!job) return;
    try {
      const update = await cancelJob(job.id);
      setSelection((current) =>
        current?.job?.id === job.id && update
          ? { ...current, job: update }
          : current,
      );
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }

  const widths = {
    "--nav-width": `${navigationWidth}px`,
    "--list-width": `${listWidth}px`,
  } as CSSProperties;

  return (
    <div
      className={focused ? "app app--reader-focus" : "app"}
      style={widths}
      onKeyDown={(event) => {
        if (event.key === "Escape") setDrawer(false);
      }}
    >
      <header className="toolbar">
        <div className="app-tools">
          <button
            type="button"
            className="icon-button"
            aria-label="Toggle library navigation"
            aria-expanded={showNav}
            onClick={() => (compact ? setDrawer(!drawer) : setNav(!nav))}
          >
            {showNav ? <PanelLeftClose /> : <PanelLeft />}
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Toggle article list"
            aria-expanded={list}
            onClick={() => setList(!list)}
          >
            <PanelsTopLeft />
          </button>
          <span className="app-name">Folio</span>
        </div>
        <div className="toolbar-actions">
          <label className="theme-label">
            <span className="sr-only">Appearance</span>
            <select
              value={theme}
              onChange={(event) => setTheme(event.target.value as Theme)}
            >
              {themes.map((option) => (
                <option key={option} value={option}>
                  {option === "oled"
                    ? "OLED"
                    : option[0]?.toUpperCase() + option.slice(1)}
                </option>
              ))}
            </select>
          </label>
          {vaultId && (
            <ImportControls
              disabled={
                busy || imports.choosing || imports.report?.status === "running"
              }
              policy={imports.policy}
              onPolicy={imports.setPolicy}
              onStart={(folder) => void imports.start(folder)}
            />
          )}
          <button
            type="button"
            className="button"
            disabled={
              !desktop ||
              busy ||
              imports.choosing ||
              imports.report?.status === "running"
            }
            onClick={() => void run(() => chooseVault("open"))}
          >
            <FolderOpen /> Open folder
          </button>
        </div>
      </header>
      {error && (
        <div className="error-banner" role="alert">
          {error}
          <button type="button" onClick={() => setError("")}>
            Dismiss
          </button>
        </div>
      )}
      <div className="panes">
        {compact && showNav && (
          <button
            className="scrim"
            aria-label="Close navigation"
            onClick={() => setDrawer(false)}
          />
        )}
        {showNav && (
          <>
            <nav
              className={`navigation${compact ? " navigation--drawer" : ""}`}
              aria-label="Library"
            >
              <div className="vault-heading">
                <span className="library-mark">
                  <LibraryBig />
                </span>
                <span>{vault?.name ?? "Library"}</span>
              </div>
              <div className="nav-items">
                {views.map((item, index) => {
                  const { name, icon: Icon } = item;
                  return (
                    <button
                      type="button"
                      key={name}
                      className={
                        view.name === name ? "nav-item current" : "nav-item"
                      }
                      aria-current={view.name === name ? "page" : undefined}
                      onClick={() => {
                        setView(item);
                        selectArticle(null);
                        setDrawer(false);
                      }}
                    >
                      <Icon /> {name}
                      {library.page && (
                        <span className="view-count">
                          {library.page.counts[index]}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            </nav>
            {!compact && (
              <Divider
                pane="navigation"
                width={navigationWidth}
                setWidth={(value) =>
                  setNavigationWidth(paneWidth("navigation", value))
                }
              />
            )}
          </>
        )}
        {list && !focused && (
          <>
            <LibraryList
              name={view.name}
              empty={view.empty}
              page={library.page}
              selected={selectedId ?? undefined}
              sort={sort}
              available={Boolean(vaultId)}
              loadingNext={library.loadingNext}
              onSort={setSort}
              onSelect={(article) => selectArticle(article.id)}
              onNext={() => void library.nextPage()}
            />
            <Divider
              pane="list"
              width={listWidth}
              setWidth={(value) => setListWidth(paneWidth("list", value))}
            />
          </>
        )}
        {selectedId && vaultId ? (
          <Reader
            key={`${vaultId}:${selectedId}`}
            vaultId={vaultId}
            articleId={selectedId}
            focused={focused}
            onFocus={setReaderFocus}
            onStatus={readingChanged}
            onError={onError}
            onUnavailable={closeArticle}
          />
        ) : (
          <main className="reader" aria-label="Reader">
            <div className="empty-state">
              <span className="empty-icon">
                {vault?.available ? <FileText /> : <BookOpen />}
              </span>
              {busy && !vault ? (
                <h1>Opening Folio…</h1>
              ) : !vault ? (
                <>
                  <h1>Your reading library</h1>
                  <p>Choose a folder for your Markdown articles.</p>
                  <div className="empty-actions">
                    <button
                      type="button"
                      className="button primary"
                      disabled={!desktop || busy}
                      onClick={() => void run(() => chooseVault("create"))}
                    >
                      <FolderPlus /> Create a library
                    </button>
                    <button
                      type="button"
                      className="button"
                      disabled={!desktop || busy}
                      onClick={() => void run(() => chooseVault("open"))}
                    >
                      Open existing folder
                    </button>
                  </div>
                </>
              ) : !vault.available ? (
                <>
                  <h1>Reconnect your library</h1>
                  <p>
                    Folio can’t find or read {vault.name}. Choose its current
                    folder to pick up where you left off.
                  </p>
                  <button
                    type="button"
                    className="button primary"
                    disabled={busy}
                    onClick={() => void run(() => chooseVault("relink"))}
                  >
                    <FolderOpen /> Reconnect folder
                  </button>
                </>
              ) : (
                <>
                  <h1>
                    {jobActive(job)
                      ? "Scanning your library"
                      : library.page?.articles.length
                        ? "Select an article"
                        : view.empty}
                  </h1>
                  <p>
                    {jobActive(job)
                      ? "Looking for Markdown files in this folder."
                      : view.id === "all" && !library.page?.articles.length
                        ? "Import Markdown files, a folder, or a ZIP. You can also drop them onto this window."
                        : ""}
                  </p>
                </>
              )}
            </div>
          </main>
        )}
      </div>
      {imports.report && (
        <ImportPanel
          report={imports.report}
          choosing={imports.choosing}
          onDismissOrCancel={() => void imports.dismissOrCancel()}
          onRetry={() => void imports.retry()}
        />
      )}
      {job && (
        <footer className="status-bar">
          <span role="status">{scanLabel(job)}</span>
          {jobActive(job) && (
            <button type="button" onClick={() => void stopScan()}>
              Cancel scan
            </button>
          )}
          {!jobActive(job) && (
            <button
              type="button"
              disabled={busy || imports.report?.status === "running"}
              onClick={() => void run(restoreVault)}
            >
              Rescan folder
            </button>
          )}
        </footer>
      )}
    </div>
  );
}

function preferredWidth(pane: Pane) {
  return paneWidth(
    pane,
    loadPreference(
      `${pane}-width`,
      limits[pane].initial,
      (value): value is number => typeof value === "number",
    ),
  );
}
