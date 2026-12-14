import { useEffect, useId, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { Search } from "lucide-react";
import { errorMessage, searchArticles } from "../native";
import type { SearchPage } from "../native";
import CatalogDialog from "./CatalogDialog";

export default function SearchPalette({
  vaultId,
  revision,
  close,
  open,
  searchHighlights,
}: {
  vaultId: string;
  revision: string;
  close: () => void;
  open: (id: string) => void;
  searchHighlights: (query: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [page, setPage] = useState<SearchPage>({ hits: [], next: null });
  const [current, setCurrent] = useState(0);
  const [waiting, setWaiting] = useState(true);
  const [problem, setProblem] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const generation = useRef<AbortController | null>(null);
  const loadingMore = useRef(false);
  const resultsId = useId();

  useEffect(() => {
    input.current?.focus();
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    generation.current = controller;
    setWaiting(true);
    setProblem("");
    setCurrent(0);
    setPage({ hits: [], next: null });
    loadingMore.current = false;
    const handle = window.setTimeout(
      () => {
        void searchArticles(vaultId, query, null)
          .then((result) => {
            if (!controller.signal.aborted) setPage(result);
          })
          .catch((error: unknown) => {
            if (!controller.signal.aborted) setProblem(errorMessage(error));
          })
          .finally(() => {
            if (!controller.signal.aborted) setWaiting(false);
          });
      },
      query ? 140 : 0,
    );
    return () => {
      window.clearTimeout(handle);
      controller.abort();
    };
  }, [vaultId, query, revision]);

  useEffect(() => {
    list.current?.children[current]?.scrollIntoView({ block: "nearest" });
  }, [current, page]);

  function more(advance = false) {
    if (page.next === null || loadingMore.current) return;
    loadingMore.current = true;
    const controller = generation.current;
    if (!controller || controller.signal.aborted) {
      loadingMore.current = false;
      return;
    }
    const previousLength = page.hits.length;
    void searchArticles(vaultId, query, page.next)
      .then((result) => {
        if (controller.signal.aborted) return;
        setPage((current) => ({
          hits: [...current.hits, ...result.hits],
          next: result.next,
        }));
        if (advance && result.hits.length) setCurrent(previousLength);
      })
      .catch((error: unknown) => {
        if (!controller.signal.aborted) setProblem(errorMessage(error));
      })
      .finally(() => {
        if (!controller.signal.aborted) loadingMore.current = false;
      });
  }

  function navigate(event: KeyboardEvent<HTMLInputElement>) {
    if (
      event.nativeEvent.isComposing ||
      event.altKey ||
      event.metaKey ||
      event.ctrlKey
    )
      return;
    if (event.key === "Enter") {
      event.preventDefault();
      const selected = page.hits[current];
      if (selected) open(selected.id);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!page.hits.length) return;
      if (
        event.key === "ArrowDown" &&
        current === page.hits.length - 1 &&
        page.next !== null
      )
        more(true);
      else
        setCurrent((selected) =>
          Math.min(
            page.hits.length - 1,
            Math.max(0, selected + (event.key === "ArrowDown" ? 1 : -1)),
          ),
        );
    }
  }

  return (
    <CatalogDialog
      title="Search library"
      close={close}
      className="search-palette"
    >
      <label className="palette-input">
        <Search />
        <input
          ref={input}
          role="combobox"
          aria-label="Search query"
          aria-controls={resultsId}
          aria-expanded="true"
          aria-activedescendant={
            page.hits[current] ? `${resultsId}-${current}` : undefined
          }
          placeholder="Search articles or enter filters"
          maxLength={400}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={navigate}
        />
      </label>
      <button
        type="button"
        className="button palette-more"
        onClick={() => searchHighlights(query)}
      >
        Search highlights and notes
      </button>
      <details className="palette-help">
        <summary>Search filters</summary>
        <p>
          Use <code>tag:</code>, <code>topic:</code>, <code>author:</code>,{" "}
          <code>status:</code>, <code>series:</code>, <code>collection:</code>,
          or <code>has:images</code>. Quote values with spaces, such as{" "}
          <code>topic:"System design"</code>.
        </p>
      </details>
      {problem && (
        <p className="catalog-error" role="alert">
          {problem}
        </p>
      )}
      {waiting && (
        <p role="status" className="catalog-hint">
          Searching…
        </p>
      )}
      {!waiting && !problem && !page.hits.length && (
        <p className="catalog-hint" role="status">
          No matching articles
        </p>
      )}
      <ul
        className="palette-results"
        id={resultsId}
        role="listbox"
        aria-label="Search results"
        ref={list}
      >
        {page.hits.map((hit, index) => (
          <li
            key={hit.id}
            role="option"
            id={`${resultsId}-${index}`}
            aria-selected={index === current}
          >
            <button type="button" tabIndex={-1} onClick={() => open(hit.id)}>
              <strong>{hit.title}</strong>
              {hit.author && <span className="catalog-meta">{hit.author}</span>}
              {hit.snippet.length > 0 && (
                <span className="palette-snippet">
                  {hit.snippet.map(({ text, hit }, part) =>
                    hit ? (
                      <mark key={part}>{text}</mark>
                    ) : (
                      <span key={part}>{text}</span>
                    ),
                  )}
                </span>
              )}
            </button>
          </li>
        ))}
      </ul>
      {page.next !== null && (
        <button
          className="button palette-more"
          type="button"
          onClick={() => more()}
        >
          More results
        </button>
      )}
    </CatalogDialog>
  );
}
