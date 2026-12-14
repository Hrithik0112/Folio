import { FileText, Star } from "lucide-react";
import type { Article, LibraryPage, LibrarySort } from "./native";

export function LibraryList({
  name,
  empty,
  page,
  selected,
  sort,
  loadingNext,
  available,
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
  onSort: (sort: LibrarySort) => void;
  onSelect: (article: Article) => void;
  onNext: () => void;
}) {
  return (
    <section className="article-list" aria-label="Articles">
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
          </select>
        )}
      </div>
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
                    {article.minutes} min · {article.status}
                  </span>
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
