import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { CSSProperties, ReactNode } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  Check,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  Highlighter,
  ListTree,
  Maximize2,
  Minimize2,
  Search,
  Star,
  Tags,
  X,
} from "lucide-react";
import {
  desktop,
  errorMessage,
  getReaderArticle,
  openReaderLink,
} from "../native";
import type { AnnotationAnchor, ReaderArticle } from "../native";
import AnnotationEditor from "../annotations/AnnotationEditor";
import { useReaderAnnotations } from "../annotations/useReaderAnnotations";
import type { PassageRequest } from "../annotations/useReaderAnnotations";
import {
  appearance,
  columnWidth,
  defaults,
  readerPreferences,
  readPreferences,
  saveReaderPreferences,
} from "./preferences";
import type { ReaderPreferences } from "./preferences";
import ReaderAppearance from "./ReaderAppearance";
import ReaderMarkdown from "./ReaderMarkdown";
import type { OpenImage } from "./ReaderMarkdown";
import ImageViewer from "./ImageViewer";
import { headings } from "./geometry";
import type { Heading } from "./geometry";
import { headingSlug, safeLink } from "./markdown";
import { useReadingPosition } from "./useReadingPosition";
import { useArticleFind } from "./useArticleFind";

const AnnotationLibrary = lazy(
  () => import("../annotations/AnnotationLibrary"),
);

type ReaderProps = {
  articleId: string;
  vaultId: string;
  focused: boolean;
  sourceRevision: number;
  annotationRevision: number;
  passage: PassageRequest | null;
  onPassageHandled: () => void;
  onAnnotationsChanged: () => void;
  favorite?: boolean;
  libraryStatus?: ReaderArticle["reading"]["status"];
  onFavorite?: () => void;
  onOrganize?: () => void;
  seriesNavigation?: ReactNode;
  onFocus: (focused: boolean) => void;
  onStatus: () => void;
  onError: (error: unknown) => void;
  onUnavailable: () => void;
};

export default function Reader(props: ReaderProps) {
  const {
    articleId,
    vaultId,
    focused,
    onFocus,
    onUnavailable,
    sourceRevision,
  } = props;
  const [article, setArticle] = useState<ReaderArticle | null>(null);
  const [failure, setFailure] = useState("");
  const [attempt, setAttempt] = useState(0);
  const sourceHash = useRef<string | null>(null);
  useEffect(() => {
    let active = true;
    void getReaderArticle(vaultId, articleId, sourceHash.current)
      .then((result) => {
        if (active && result) {
          sourceHash.current = result.sourceHash;
          setFailure("");
          setArticle(result);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          sourceHash.current = null;
          setArticle(null);
          setFailure(errorMessage(error));
        }
      });
    return () => {
      active = false;
    };
  }, [vaultId, articleId, attempt, sourceRevision]);

  if (article) return <ReadingArticle {...props} article={article} />;
  return (
    <main className="reader" aria-label="Reader">
      <div className="empty-state">
        <h1>{failure ? "Article unavailable" : "Opening article…"}</h1>
        {failure && (
          <>
            <p role="alert">{failure}</p>
            <div className="empty-actions">
              <button
                type="button"
                className="button primary"
                onClick={() => {
                  setFailure("");
                  setAttempt(attempt + 1);
                }}
              >
                Try again
              </button>
              <button type="button" className="button" onClick={onUnavailable}>
                Back to library
              </button>
            </div>
          </>
        )}
        {focused && !failure && (
          <button
            type="button"
            className="button"
            onClick={() => onFocus(false)}
          >
            Exit focus
          </button>
        )}
      </div>
    </main>
  );
}

function ReadingArticle({
  article,
  focused,
  onFocus,
  onStatus,
  onError,
  favorite,
  libraryStatus,
  onFavorite,
  onOrganize,
  seriesNavigation,
  articleId,
  vaultId,
  annotationRevision,
  passage,
  onPassageHandled,
  onAnnotationsChanged,
}: ReaderProps & { article: ReaderArticle }) {
  const [preferences, setPreferences] =
    useState<ReaderPreferences>(readPreferences);
  const [popover, setPopover] = useState<"outline" | "appearance" | null>(null);
  const [findOpen, setFindOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [outline, setOutline] = useState<Heading[]>([]);
  const [image, setImage] = useState<OpenImage | null>(null);
  const [newHighlight, setNewHighlight] = useState<AnnotationAnchor | null>(
    null,
  );
  const [highlightsOpen, setHighlightsOpen] = useState(false);
  const scroll = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const wrap = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const panelId = useId();

  const layout = JSON.stringify([preferences, focused, findOpen]);
  const position = useReadingPosition(
    article,
    scroll,
    body,
    layout,
    libraryStatus,
    onStatus,
    onError,
  );
  const { jump } = position;
  const find = useArticleFind(findOpen, query, scroll, body, wrap, jump);
  const annotations = useReaderAnnotations({
    vaultId,
    articleId,
    sourceHash: article.sourceHash,
    revision: annotationRevision,
    body,
    wrap,
    scroll,
    jump,
    onError,
  });
  const { jumpTo, capture } = annotations;

  useEffect(() => {
    if (passage?.articleId === articleId && jumpTo(passage.id))
      onPassageHandled();
  }, [articleId, passage, jumpTo, onPassageHandled]);

  useLayoutEffect(() => {
    if (body.current) setOutline(headings(body.current));
  }, [article.markdown]);
  useEffect(() => {
    saveReaderPreferences(preferences);
  }, [preferences]);
  useEffect(() => {
    if (findOpen) {
      input.current?.focus();
      input.current?.select();
    }
  }, [findOpen]);

  useEffect(() => {
    if (!popover) return;
    function outside(event: PointerEvent) {
      if (
        event.target instanceof Node &&
        !popoverRef.current?.contains(event.target)
      )
        setPopover(null);
    }
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [popover]);

  const onHeading = useCallback(
    (id: string) => {
      const viewport = scroll.current;
      if (!viewport || !body.current) return;
      const entries = Array.from(
        body.current.querySelectorAll<HTMLElement>(
          "h1[id],h2[id],h3[id],h4[id],h5[id],h6[id]",
        ),
      );
      const heading =
        entries.find((entry) => entry.id === id) ??
        entries.find((entry) => entry.id === headingSlug(id));
      if (!id || id === "top") jump(0);
      else if (heading)
        jump(
          viewport.scrollTop +
            heading.getBoundingClientRect().top -
            viewport.getBoundingClientRect().top -
            8,
        );
      setPopover(null);
      viewport.focus({ preventScroll: true });
    },
    [jump],
  );

  const startFind = useCallback(() => {
    setPopover(null);
    setFindOpen(true);
    input.current?.focus();
    input.current?.select();
  }, []);

  useEffect(() => {
    if (!desktop) return;
    const listener = getCurrentWebviewWindow().listen<string>(
      "menu:reader-action",
      ({ payload }) => {
        if (image) return;
        if (payload === "reader-find") startFind();
        if (payload === "reader-focus") onFocus(!focused);
        if (payload === "reader-outline" && outline.length)
          setPopover((value) => (value === "outline" ? null : "outline"));
      },
    );
    void listener.catch(onError);
    return () => {
      void listener.then((unlisten) => unlisten()).catch(console.error);
    };
  }, [focused, image, onError, onFocus, outline.length, startFind]);

  useEffect(() => {
    function onKey(event: globalThis.KeyboardEvent) {
      if (
        image ||
        event.defaultPrevented ||
        document.querySelector("dialog[open]")
      )
        return;
      const command = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (command && event.shiftKey && key === "h") {
        const choice = capture();
        if (choice) {
          event.preventDefault();
          setNewHighlight(choice.anchor);
        }
      } else if (command && key === "f") {
        event.preventDefault();
        if (event.shiftKey) onFocus(!focused);
        else startFind();
      } else if (command && ["+", "=", "-", "0"].includes(key)) {
        event.preventDefault();
        setPreferences((current) =>
          readerPreferences({
            ...current,
            size:
              key === "0"
                ? defaults.size
                : current.size + (key === "-" ? -1 : 1),
          }),
        );
      } else if (event.key === "Escape") {
        if (popover) setPopover(null);
        else if (findOpen) {
          setFindOpen(false);
          scroll.current?.focus({ preventScroll: true });
        } else if (focused) onFocus(false);
        else return;
        event.preventDefault();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [capture, findOpen, focused, image, onFocus, popover, startFind]);

  const style = {
    "--reading-font": appearance.bodyStacks[preferences.font],
    "--reading-code-font": appearance.codeStacks[preferences.codeFont],
    "--reading-size": `${preferences.size}px`,
    "--reading-leading": preferences.lineHeight,
    "--reading-width": `${columnWidth(preferences)}ch`,
    "--reading-spacing": `${preferences.spacing}em`,
    "--reading-align": preferences.justify ? "justify" : "start",
  } as CSSProperties;
  const source = safeLink(article.sourceUrl ?? "");
  const completed = position.status === "completed";
  const titleInBody =
    outline[0]?.level === 1 && outline[0].label.trim() === article.title.trim();
  const percent = Math.round(position.progress * 100);

  return (
    <main
      className="reader-view"
      data-theme={
        preferences.theme === "inherit" ? undefined : preferences.theme
      }
      style={style}
      aria-label={`Reader · ${article.title}`}
    >
      <div className="reader-toolbar" ref={popoverRef}>
        <div className="reader-toolbar-tools">
          {onFavorite && (
            <button
              type="button"
              className="icon-button"
              aria-label="Favorite article"
              title="Favorite article"
              aria-pressed={favorite ?? false}
              onClick={onFavorite}
            >
              <Star fill={favorite ? "currentColor" : "none"} />
            </button>
          )}
          {onOrganize && (
            <button
              type="button"
              className="icon-button"
              aria-label="Organize article"
              title="Organize article"
              onClick={onOrganize}
            >
              <Tags />
            </button>
          )}

          <button
            type="button"
            className="icon-button"
            title="Article highlights"
            aria-label="Article highlights"
            onClick={() => setHighlightsOpen(true)}
          >
            <Highlighter />
          </button>
          <button
            type="button"
            className="icon-button"
            title="Outline"
            aria-label="Article outline"
            disabled={!outline.length}
            aria-expanded={popover === "outline"}
            aria-controls={popover === "outline" ? panelId : undefined}
            onClick={() => setPopover(popover === "outline" ? null : "outline")}
          >
            <ListTree />
          </button>
          <button
            type="button"
            className="icon-button"
            title="Find in article"
            aria-label="Find in article"
            aria-expanded={findOpen}
            onClick={() => (findOpen ? setFindOpen(false) : startFind())}
          >
            <Search />
          </button>
          <button
            type="button"
            className="icon-button reader-type-button"
            title="Reading appearance"
            aria-label="Reading appearance"
            aria-expanded={popover === "appearance"}
            aria-controls={popover === "appearance" ? panelId : undefined}
            onClick={() =>
              setPopover(popover === "appearance" ? null : "appearance")
            }
          >
            Aa
          </button>
          <button
            type="button"
            className="icon-button"
            title={focused ? "Exit focus mode" : "Enter focus mode"}
            aria-label={focused ? "Exit focus mode" : "Enter focus mode"}
            aria-pressed={focused}
            onClick={() => onFocus(!focused)}
          >
            {focused ? <Minimize2 /> : <Maximize2 />}
          </button>
        </div>
        {popover === "appearance" && (
          <ReaderAppearance
            value={preferences}
            change={setPreferences}
            id={panelId}
          />
        )}
        {popover === "outline" && (
          <nav
            className="reader-popover reader-outline"
            aria-label="Article outline"
            id={panelId}
          >
            <ul>
              {outline.map((heading) => (
                <li
                  key={heading.id}
                  style={
                    {
                      "--heading-depth": Math.max(0, heading.level - 1),
                    } as CSSProperties
                  }
                >
                  <button
                    type="button"
                    aria-current={
                      position.activeHeading === heading.id
                        ? "location"
                        : undefined
                    }
                    onClick={() => onHeading(heading.id)}
                  >
                    {heading.label}
                  </button>
                </li>
              ))}
            </ul>
          </nav>
        )}
      </div>
      {seriesNavigation}
      {annotations.jumpFailure && (
        <div className="annotation-jump-notice" role="status">
          {annotations.jumpFailure}
          <button
            className="button"
            type="button"
            onClick={annotations.clearFailure}
          >
            Dismiss
          </button>
        </div>
      )}
      {findOpen && (
        <form
          className="reader-find"
          role="search"
          onSubmit={(event) => {
            event.preventDefault();
            find.step(1);
          }}
        >
          <label className="sr-only" htmlFor={`${panelId}-find`}>
            Find text in article
          </label>
          <input
            ref={input}
            id={`${panelId}-find`}
            placeholder="Find in article"
            value={query}
            maxLength={160}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && event.shiftKey) {
                event.preventDefault();
                find.step(-1);
              }
            }}
          />
          <span role="status">
            {query.trim()
              ? find.count
                ? `${find.index + 1} of ${find.count}${find.count === 1000 ? "+" : ""}`
                : "No matches"
              : ""}
          </span>
          <button
            type="button"
            className="icon-button"
            aria-label="Previous match"
            disabled={!find.count}
            onClick={() => find.step(-1)}
          >
            <ChevronUp />
          </button>
          <button
            type="submit"
            className="icon-button"
            aria-label="Next match"
            disabled={!find.count}
          >
            <ChevronDown />
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Close find"
            onClick={() => {
              setFindOpen(false);
              scroll.current?.focus({ preventScroll: true });
            }}
          >
            <X />
          </button>
        </form>
      )}
      <div
        className="reader-scroll"
        ref={scroll}
        tabIndex={0}
        aria-label="Article text"
        onScroll={position.onScroll}
        onWheel={position.noteGesture}
        onPointerDown={position.noteGesture}
        onPointerMove={(event) => {
          if (event.buttons) position.noteGesture();
        }}
        onTouchMove={position.noteGesture}
        onKeyDown={(event) => {
          if (event.target !== scroll.current) return;
          if (
            [
              " ",
              "PageDown",
              "PageUp",
              "Home",
              "End",
              "ArrowDown",
              "ArrowUp",
            ].includes(event.key)
          )
            position.noteGesture();
          if (event.key === " " && scroll.current) {
            event.preventDefault();
            jump(
              scroll.current.scrollTop +
                scroll.current.clientHeight * (event.shiftKey ? -0.9 : 0.9),
            );
          }
        }}
      >
        <article className="reader-page">
          <header className="reader-article-header">
            {!titleInBody && <h1>{article.title}</h1>}
            <p>
              {[article.author, `${article.minutes} min read`]
                .filter(Boolean)
                .join(" · ")}
              {source && (
                <button
                  type="button"
                  className="reader-source"
                  aria-label="Open original article"
                  title="Open original article"
                  onClick={() => void openReaderLink(source).catch(onError)}
                >
                  <ExternalLink />
                </button>
              )}
            </p>
          </header>
          <div className="reader-text-wrap" ref={wrap}>
            <div className="reader-markdown" ref={body}>
              <ReaderMarkdown
                article={article}
                onImage={setImage}
                onHeading={onHeading}
                onError={onError}
              />
            </div>
            {annotations.layout?.marks.length ? (
              <div className="annotation-marks" aria-hidden="true">
                {annotations.layout.marks.map(
                  ({ x, y, width, height, color, id }, index) => (
                    <span
                      key={`${id}-${index}`}
                      data-color={color}
                      data-target={id === annotations.targetId || undefined}
                      style={{ left: x, top: y, width, height }}
                    />
                  ),
                )}
              </div>
            ) : null}
            {findOpen && (
              <div className="reader-find-marks" aria-hidden="true">
                {find.marks.map(({ x, y, width, height, active }, index) => (
                  <span
                    key={index}
                    className={active ? "current" : undefined}
                    style={{ left: x, top: y, width, height }}
                  />
                ))}
              </div>
            )}
          </div>
        </article>
      </div>
      <div className="reader-status">
        <div className="reader-progress">
          <progress
            value={percent}
            max={100}
            aria-label="Position in article"
          />
          <span>{percent}%</span>
        </div>
        <button
          type="button"
          className="button"
          aria-pressed={completed}
          onClick={() => position.mark(!completed)}
        >
          {completed && <Check />}
          {completed ? "Completed" : "Mark read"}
        </button>
      </div>
      {annotations.selection && !newHighlight && !highlightsOpen && !image && (
        <button
          className="button annotation-selection"
          type="button"
          style={{
            left: annotations.selection.x,
            top: annotations.selection.y,
          }}
          aria-keyshortcuts="Meta+Shift+H"
          onPointerDown={(event) => event.preventDefault()}
          onClick={() => setNewHighlight(annotations.selection?.anchor ?? null)}
        >
          <Highlighter /> Add highlight
        </button>
      )}
      {newHighlight && (
        <AnnotationEditor
          vaultId={vaultId}
          articleId={articleId}
          anchor={newHighlight}
          changed={() => {
            document.getSelection()?.removeAllRanges();
            onAnnotationsChanged();
          }}
          close={() => setNewHighlight(null)}
        />
      )}
      {highlightsOpen && (
        <Suspense fallback={null}>
          <AnnotationLibrary
            vaultId={vaultId}
            articleId={articleId}
            revision={annotationRevision}
            unresolved={annotations.layout?.unresolved}
            changed={onAnnotationsChanged}
            close={() => setHighlightsOpen(false)}
            jump={(item) => {
              setHighlightsOpen(false);
              window.setTimeout(() => jumpTo(item.id), 0);
            }}
          />
        </Suspense>
      )}
      {image && <ImageViewer image={image} close={() => setImage(null)} />}
    </main>
  );
}
