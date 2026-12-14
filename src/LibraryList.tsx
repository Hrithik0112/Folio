import { useEffect, useRef } from "react";
import type { ReactNode } from "react";
import { FileText, Star } from "lucide-react";
import type {
  Article,
  LibraryPage,
  LibraryScope,
  LibrarySort,
  Named,
} from "./native";

export function LibraryList({
  name,
  empty,
  page,
  selected,
  sort,
  loadingNext,
  available,
  tags,
  tagId,
  scope,
  series,
  onTag,
  onSort,
  onSelect,
  onNext,
}: {
  name: string;
  empty: string;
  page: LibraryPage | null;
  selected: string | undefined;
  sort: LibrarySort;
  loadingNext: boolean;
  available: boolean;
  tags: Named[];
  tagId: string | null;
  scope: LibraryScope | null;
  series?: ReactNode;
  onTag: (tagId: string | null) => void;
  onSort: (sort: LibrarySort) => void;
  onSelect: (article: Article) => void;
  onNext: () => void;
}) {
  const list = useRef<HTMLElement>(null);
  useEffect(() => {
    list.current
      ?.querySelector("[aria-pressed='true']")
      ?.scrollIntoView({ block: "nearest" });
  }, [selected]);
  return (
    <section
      className="article-list"
      aria-label="Articles"
      ref={list}
      tabIndex={0}
    >
      <div className="article-list-header">
        <h2>{name}</h2>
        {available && (
          <select
            className="list-sort"
            aria-label="Sort articles"
            value={sort}
            onChange={(event) => onSort(event.target.value as LibrarySort)}
          >
            <option value="imported">Date added</option>
            <option value="modified">Modified</option>
            <option value="title">Title</option>
            <option value="lastOpened">Last opened</option>
            <option value="seriesPosition">Series part</option>
            {scope?.kind === "collection" && (
              <option value="collectionOrder">Collection order</option>
            )}
          </select>
        )}
      </div>
      {tags.length > 0 && (
        <label className="library-tag-select">
          <span className="sr-only">Filter by tag</span>
          <select
            className="list-sort"
            value={tagId ?? ""}
            onChange={(event) => onTag(event.target.value || null)}
          >
            <option value="">All tags</option>
            {tags.map((tag) => (
              <option key={tag.id} value={tag.id}>
                {tag.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {series}
      {page?.articles.length ? (
        <ul className="article-rows">
          {page.articles.map((article) => (
            <li key={article.id}>
              <button
                type="button"
                className="article-row"
                aria-pressed={selected === article.id}
                onClick={() => onSelect(article)}
              >
                <span className="article-thumbnail">
                  {article.thumbnail ? (
                    <img src={article.thumbnail} alt="" loading="lazy" />
                  ) : (
                    <FileText />
                  )}
                </span>
                <span className="article-row-content">
                  <strong>{article.title}</strong>
                  {article.author && (
                    <span className="article-author">{article.author}</span>
                  )}
                  <span className="article-meta">
                    {article.seriesPart != null &&
                      `Part ${article.seriesPart} · `}
                    {article.minutes} min · {article.status}
                  </span>
                  {article.supplemental && (
                    <span className="catalog-meta">Supplemental</span>
                  )}
                  {article.duplicatePart && (
                    <span className="part-conflict">Duplicate part</span>
                  )}
                </span>
                {article.favorite && (
                  <Star className="article-favorite" aria-label="Favorite" />
                )}
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p>
          {!available
            ? "Open a library to get started."
            : page
              ? empty
              : "Loading articles…"}
        </p>
      )}
      {page?.next && (
        <button
          type="button"
          className="button load-more"
          onClick={onNext}
          disabled={loadingNext}
        >
          {loadingNext ? "Loading…" : "Load more"}
        </button>
      )}
    </section>
  );
}
