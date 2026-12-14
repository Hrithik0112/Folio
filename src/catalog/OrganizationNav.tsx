import type { CSSProperties } from "react";
import { FolderTree, LibraryBig, ListOrdered, Tags } from "lucide-react";
import type { LibraryScope, Named, Organization } from "../native";
import { topicRows } from "./organization";

export default function OrganizationNav({
  overview,
  scope,
  tagId,
  open,
  onScope,
  onTag,
}: {
  overview: Organization | null;
  scope: LibraryScope | null;
  tagId: string | null;
  open: () => void;
  onScope: (scope: LibraryScope) => void;
  onTag: (id: string | null) => void;
}) {
  function shelf(kind: "collection" | "series", entity: Named) {
    const active = scope?.kind === kind && scope.id === entity.id;
    return (
      <button
        type="button"
        className={active ? "nav-item current" : "nav-item"}
        key={entity.id}
        aria-current={active ? "page" : undefined}
        onClick={() => onScope({ kind, id: entity.id })}
      >
        <span>{entity.name}</span>
        <span className="view-count">{entity.count}</span>
      </button>
    );
  }
  const topics = topicRows(overview?.topics ?? []);
  return (
    <div className="organization-nav">
      <button type="button" className="nav-item manage-library" onClick={open}>
        <FolderTree /> Organize library
      </button>
      {topics.length > 0 && (
        <details open>
          <summary>
            <FolderTree /> Topics
          </summary>
          {topics.map(({ topic, depth }) => {
            const active = scope?.kind === "topic" && scope.id === topic.id;
            return (
              <button
                type="button"
                key={topic.id}
                className={active ? "nav-item current" : "nav-item"}
                aria-current={active ? "page" : undefined}
                style={{ "--topic-depth": Math.min(depth, 8) } as CSSProperties}
                onClick={() => onScope({ kind: "topic", id: topic.id })}
              >
                <span>{topic.name}</span>
                <span className="view-count">{topic.count}</span>
              </button>
            );
          })}
        </details>
      )}
      {Boolean(overview?.tags.length) && (
        <details open>
          <summary>
            <Tags /> Tags
          </summary>
          {overview?.tags.map((tag) => (
            <button
              type="button"
              key={tag.id}
              className={tag.id === tagId ? "nav-item current" : "nav-item"}
              aria-pressed={tag.id === tagId}
              onClick={() => onTag(tag.id === tagId ? null : tag.id)}
            >
              <span>{tag.name}</span>
              <span className="view-count">{tag.count}</span>
            </button>
          ))}
        </details>
      )}
      {Boolean(overview?.collections.length) && (
        <details open>
          <summary>
            <LibraryBig /> Collections
          </summary>
          {overview?.collections.map((entity) => shelf("collection", entity))}
        </details>
      )}
      {Boolean(overview?.series.length) && (
        <details open>
          <summary>
            <ListOrdered /> Series
          </summary>
          {overview?.series.map((entity) => shelf("series", entity))}
        </details>
      )}
    </div>
  );
}
