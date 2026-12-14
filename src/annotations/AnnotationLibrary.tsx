import { useEffect, useState } from "react";
import CatalogDialog from "../catalog/CatalogDialog";
import {
  changeAnnotation,
  errorMessage,
  exportAnnotations,
  listAnnotations,
} from "../native";
import type { Annotation } from "../native";
import AnnotationEditor from "./AnnotationEditor";

type Props = {
  vaultId: string;
  articleId?: string;
  initialQuery?: string;
  unresolved?: ReadonlySet<string>;
  revision: number;
  close: () => void;
  changed: () => void;
  jump: (item: Annotation) => void;
};

export default function AnnotationLibrary({
  vaultId,
  articleId,
  initialQuery = "",
  unresolved,
  revision,
  close,
  changed,
  jump,
}: Props) {
  const [query, setQuery] = useState(() =>
    initialQuery.slice(0, 200).replace(/[\uD800-\uDFFF]$/u, ""),
  );
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<Awaited<
    ReturnType<typeof listAnnotations>
  > | null>(null);
  const [loading, setLoading] = useState(true);
  const [editing, setEditing] = useState<Annotation | null>(null);
  const [removing, setRemoving] = useState<Annotation | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState("");
  const [notice, setNotice] = useState("");

  useEffect(() => {
    let current = true;
    setLoading(true);
    setFailure("");
    const timer = window.setTimeout(
      async () => {
        try {
          const result = await listAnnotations(
            vaultId,
            articleId ?? null,
            query,
            offset,
          );
          if (!current) return;
          if (offset && !result.items.length) setOffset(0);
          else setPage(result);
        } catch (error) {
          if (current) {
            setPage(null);
            setFailure(errorMessage(error));
          }
        } finally {
          if (current) setLoading(false);
        }
      },
      query ? 120 : 0,
    );
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [vaultId, articleId, query, offset, revision]);

  async function remove(item: Annotation) {
    setBusy(true);
    setFailure("");
    try {
      await changeAnnotation(vaultId, { type: "delete", id: item.id });
      setRemoving(null);
      setNotice("Highlight deleted.");
      changed();
    } catch (error) {
      setFailure(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function exportMatches() {
    setBusy(true);
    setFailure("");
    setNotice("");
    try {
      const count = await exportAnnotations(vaultId, articleId ?? null, query);
      if (count !== null)
        setNotice(`Exported ${count} highlight${count === 1 ? "" : "s"}.`);
    } catch (error) {
      setFailure(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <CatalogDialog
        title={articleId ? "Article highlights" : "Highlights and notes"}
        className="annotation-library"
        close={() => {
          if (!busy) close();
        }}
      >
        <div
          className="catalog-dialog-body catalog-stack"
          aria-busy={loading || busy}
        >
          <div className="annotation-search">
            <input
              type="search"
              aria-label="Search highlights and notes"
              placeholder="Search highlights and notes"
              value={query}
              maxLength={200}
              onChange={(event) => {
                setQuery(event.target.value);
                setOffset(0);
                setNotice("");
              }}
            />
            <button
              type="button"
              className="button"
              disabled={busy || loading || !page?.items.length}
              onClick={() => void exportMatches()}
            >
              Export Markdown
            </button>
          </div>
          {failure && (
            <p className="catalog-error" role="alert">
              {failure}
            </p>
          )}
          {notice && (
            <p className="annotation-status" role="status">
              {notice}
            </p>
          )}
          {loading ? (
            <p role="status">Loading highlights…</p>
          ) : page && page.items.length === 0 ? (
            <p>
              {query.trim()
                ? "No matching highlights."
                : "Select text in an article to save a highlight."}
            </p>
          ) : (
            <ul className="annotation-list">
              {page?.items.map((item) => (
                <li key={item.id}>
                  {!articleId && <h3>{item.title}</h3>}
                  <blockquote data-color={item.color}>
                    {item.anchor.quote}
                  </blockquote>
                  {item.note && <p className="annotation-note">{item.note}</p>}
                  {!item.available && (
                    <p className="annotation-status">Article unavailable</p>
                  )}
                  {unresolved?.has(item.id) && (
                    <p className="annotation-status">
                      Passage could not be located in this version.
                    </p>
                  )}
                  <div className="annotation-actions">
                    <button
                      type="button"
                      className="button"
                      disabled={
                        busy || !item.available || unresolved?.has(item.id)
                      }
                      onClick={() => jump(item)}
                    >
                      Go to passage
                    </button>
                    <button
                      type="button"
                      className="button"
                      disabled={busy}
                      onClick={() => setEditing(item)}
                    >
                      Edit
                    </button>
                    <button
                      type="button"
                      className="button"
                      disabled={busy}
                      onClick={() => setRemoving(item)}
                    >
                      Delete
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
          {(offset !== 0 || page?.next != null) && (
            <nav
              className="annotation-actions"
              aria-label="Highlight results pages"
            >
              <button
                type="button"
                className="button"
                disabled={busy || loading || offset === 0}
                onClick={() => setOffset(Math.max(0, offset - 40))}
              >
                Previous
              </button>
              <button
                type="button"
                className="button"
                disabled={busy || loading || page?.next == null}
                onClick={() => {
                  if (page?.next != null) setOffset(page.next);
                }}
              >
                Next
              </button>
            </nav>
          )}
        </div>
      </CatalogDialog>
      {editing && (
        <AnnotationEditor
          vaultId={vaultId}
          item={editing}
          changed={changed}
          close={() => setEditing(null)}
        />
      )}
      {removing && (
        <CatalogDialog
          title="Delete highlight?"
          close={() => {
            if (!busy) setRemoving(null);
          }}
        >
          <div className="catalog-dialog-body catalog-stack">
            <p>The highlight and its note will be removed.</p>
            {failure && (
              <p className="catalog-error" role="alert">
                {failure}
              </p>
            )}
            <div className="annotation-actions">
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => setRemoving(null)}
              >
                Cancel
              </button>
              <button
                type="button"
                className="button primary"
                disabled={busy}
                onClick={() => void remove(removing)}
              >
                Delete highlight
              </button>
            </div>
          </div>
        </CatalogDialog>
      )}
    </>
  );
}
