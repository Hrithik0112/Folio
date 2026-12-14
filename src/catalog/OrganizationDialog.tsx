import { useRef, useState } from "react";
import type { FormEvent } from "react";
import { ArrowDown, ArrowUp, FolderOpen } from "lucide-react";
import { errorMessage, revealArticle } from "../native";
import type {
  ArticleOrganization,
  ArticleStatus,
  Group,
  Named,
  Organization,
  OrganizationChange,
  SeriesMembership,
} from "../native";
import CatalogDialog from "./CatalogDialog";
import { topicRows } from "./organization";

type Section = "article" | "topics" | "tags" | "collections" | "series";
type Change = (
  change: OrganizationChange,
) => Promise<string | null | undefined>;
type EditorProps = { overview: Organization; busy: boolean; save: Change };
const statusLabels: Record<ArticleStatus, string> = {
  unread: "Unread",
  reading: "Reading",
  completed: "Completed",
};

export default function OrganizationDialog({
  overview,
  article,
  articleId,
  vaultId,
  close,
  change,
}: {
  overview: Organization | null;
  article: ArticleOrganization | null;
  articleId: string | null;
  vaultId: string;
  close: () => void;
  change: (change: OrganizationChange) => Promise<string | null>;
}) {
  const [section, setSection] = useState<Section>(
    articleId ? "article" : "topics",
  );
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState("");
  const locked = useRef(false);
  const sections: { id: Section; name: string }[] = [
    { id: "article", name: "Article" },
    { id: "topics", name: "Topics" },
    { id: "tags", name: "Tags" },
    { id: "collections", name: "Collections" },
    { id: "series", name: "Series" },
  ];

  async function save(operation: OrganizationChange) {
    if (locked.current) return;
    locked.current = true;
    setBusy(true);
    setFailure("");
    try {
      return await change(operation);
    } catch (error) {
      setFailure(errorMessage(error));
    } finally {
      locked.current = false;
      setBusy(false);
    }
  }

  return (
    <CatalogDialog
      title="Organize library"
      close={close}
      className="organization-dialog"
    >
      <nav className="organize-sections" aria-label="Organization settings">
        {sections
          .filter(({ id }) => articleId || id !== "article")
          .map(({ id, name }) => (
            <button
              type="button"
              key={id}
              className="button"
              aria-current={section === id ? "page" : undefined}
              onClick={() => {
                setSection(id);
                setFailure("");
              }}
            >
              {name}
            </button>
          ))}
      </nav>
      {failure && (
        <p className="catalog-error" role="alert">
          {failure}
        </p>
      )}
      <div className="catalog-dialog-body">
        {!overview ? (
          <p className="catalog-hint">Loading organization…</p>
        ) : section === "topics" ? (
          <TopicEditor overview={overview} busy={busy} save={save} />
        ) : section === "tags" ? (
          <GroupEditor
            key="tags"
            overview={overview}
            busy={busy}
            save={save}
            group="tag"
          />
        ) : section === "collections" ? (
          <GroupEditor
            key="collections"
            overview={overview}
            busy={busy}
            save={save}
            group="collection"
          />
        ) : section === "series" ? (
          <GroupEditor
            key="series"
            overview={overview}
            busy={busy}
            save={save}
            group="series"
          />
        ) : article && articleId ? (
          <ArticleEditor
            key={articleId}
            articleId={articleId}
            article={article}
            overview={overview}
            busy={busy}
            reveal={() =>
              void revealArticle(vaultId, articleId).catch((error) =>
                setFailure(errorMessage(error)),
              )
            }
            save={save}
          />
        ) : (
          <p className="catalog-hint">
            Select an article to edit its organization.
          </p>
        )}
      </div>
    </CatalogDialog>
  );
}

function TopicEditor({ overview, busy, save }: EditorProps) {
  const [id, setId] = useState("");
  const [name, setName] = useState("");
  const [parent, setParent] = useState("");
  const topics = topicRows(overview.topics);

  function load(id: string) {
    const topic = overview.topics.find((item) => item.id === id);
    setId(id);
    setName(topic?.name ?? "");
    setParent(topic?.parentId ?? "");
  }
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const saved = await save({
      type: "saveTopic",
      id: id || null,
      name,
      parentId: parent || null,
    });
    if (saved) setId(saved);
  }

  return (
    <form className="catalog-form" onSubmit={(event) => void submit(event)}>
      <label>
        Topic
        <select value={id} onChange={(event) => load(event.target.value)}>
          <option value="">Create a topic</option>
          {topics.map(({ topic, depth }) => (
            <option value={topic.id} key={topic.id}>
              {"  ".repeat(Math.min(depth, 12))}
              {topic.name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Topic name
        <input
          required
          maxLength={100}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </label>
      <label>
        Parent topic
        <select
          value={parent}
          onChange={(event) => setParent(event.target.value)}
        >
          <option value="">Top level</option>
          {topics
            .filter(({ topic }) => topic.id !== id)
            .map(({ topic, depth }) => (
              <option value={topic.id} key={topic.id}>
                {"  ".repeat(Math.min(depth, 12))}
                {topic.name}
              </option>
            ))}
        </select>
      </label>
      <button
        type="submit"
        className="button primary"
        disabled={busy || !name.trim()}
      >
        {id ? "Save topic" : "Create topic"}
      </button>
    </form>
  );
}

const groupNames: Record<Group, string> = {
  tag: "tag",
  collection: "collection",
  series: "series",
};

function GroupEditor({
  overview,
  busy,
  save,
  group,
}: EditorProps & { group: Group }) {
  const [id, setId] = useState("");
  const [name, setName] = useState("");
  const [target, setTarget] = useState("");
  const [removing, setRemoving] = useState(false);
  const items =
    group === "tag"
      ? overview.tags
      : group === "collection"
        ? overview.collections
        : overview.series;
  const groupName = groupNames[group];

  function load(id: string) {
    setId(id);
    setName(items.find((item) => item.id === id)?.name ?? "");
    setTarget("");
    setRemoving(false);
  }
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const saved = await save({
      type: "saveGroup",
      group,
      id: id || null,
      name,
    });
    if (saved) setId(saved);
  }
  async function removeOrMerge(target?: string) {
    const result = await save(
      target
        ? { type: "mergeTags", from: id, into: target }
        : { type: "removeTag", id },
    );
    if (result !== undefined) load(target ?? "");
  }

  return (
    <div className="catalog-stack">
      <form className="catalog-form" onSubmit={(event) => void submit(event)}>
        <label>
          {groupName[0]?.toUpperCase() + groupName.slice(1)}
          <select value={id} onChange={(event) => load(event.target.value)}>
            <option value="">
              Create {group === "series" ? "a series" : `a ${groupName}`}
            </option>
            {items.map((item) => (
              <option value={item.id} key={item.id}>
                {item.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Name
          <input
            required
            maxLength={100}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <button
          type="submit"
          className="button primary"
          disabled={busy || !name.trim()}
        >
          {id ? `Rename ${groupName}` : `Create ${groupName}`}
        </button>
      </form>
      {group === "tag" && id && (
        <div className="tag-operations">
          <label>
            Merge into
            <select
              value={target}
              onChange={(event) => setTarget(event.target.value)}
            >
              <option value="">Choose a tag</option>
              {items
                .filter((item) => item.id !== id)
                .map((item) => (
                  <option value={item.id} key={item.id}>
                    {item.name}
                  </option>
                ))}
            </select>
          </label>
          <button
            type="button"
            className="button"
            disabled={busy || !target}
            onClick={() => void removeOrMerge(target)}
          >
            Merge tags
          </button>
          {!removing ? (
            <button
              type="button"
              className="button"
              disabled={busy}
              onClick={() => setRemoving(true)}
            >
              Remove tag…
            </button>
          ) : (
            <div className="catalog-confirm">
              <p>Remove this tag from its articles?</p>
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => void removeOrMerge()}
              >
                Remove tag
              </button>
              <button
                type="button"
                className="button"
                onClick={() => setRemoving(false)}
              >
                Cancel
              </button>
            </div>
          )}
        </div>
      )}
      {group === "series" && overview.suggestions.length > 0 && (
        <section className="series-suggestions">
          <h3>Series suggestions</h3>
          <ul>
            {overview.suggestions.map(({ articleId, title, suggestion }) => (
              <li key={articleId}>
                <div>
                  <strong>{title}</strong>
                  <span>
                    {suggestion.name} · Part {suggestion.part}
                  </span>
                </div>
                <button
                  type="button"
                  className="button"
                  disabled={busy}
                  onClick={() =>
                    void save({ type: "confirmSuggestion", articleId })
                  }
                >
                  Confirm
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

function ArticleEditor({
  articleId,
  article,
  overview,
  busy,
  save,
  reveal,
}: EditorProps & {
  articleId: string;
  article: ArticleOrganization;
  reveal: () => void;
}) {
  const [addingSeries, setAddingSeries] = useState("");
  const suggestion = article.suggestion;
  const topics = topicRows(overview.topics);
  const unassigned = overview.series.filter(
    ({ id }) => !article.series.some((entry) => entry.seriesId === id),
  );
  return (
    <div className="catalog-stack article-organizer">
      <div className="article-organization-actions">
        <label>
          Reading status
          <select
            value={article.status}
            disabled={busy}
            onChange={(event) =>
              void save({
                type: "setStatus",
                articleId,
                status: event.target.value as ArticleStatus,
              })
            }
          >
            {Object.entries(statusLabels).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="button"
          aria-pressed={article.favorite}
          disabled={busy}
          onClick={() => void save({ type: "toggleFavorite", articleId })}
        >
          {article.favorite ? "Remove favorite" : "Add to favorites"}
        </button>
        <button type="button" className="button" onClick={reveal}>
          <FolderOpen /> Reveal in Finder
        </button>
      </div>
      <label>
        Primary topic
        <select
          value={article.topicId ?? ""}
          disabled={busy}
          onChange={(event) =>
            void save({
              type: "assignTopic",
              articleId,
              topicId: event.target.value || null,
            })
          }
        >
          <option value="">No topic</option>
          {topics.map(({ topic, depth }) => (
            <option value={topic.id} key={topic.id}>
              {"  ".repeat(Math.min(depth, 12))}
              {topic.name}
            </option>
          ))}
        </select>
      </label>
      <fieldset disabled={busy}>
        <legend>Tags</legend>
        {overview.tags.length ? (
          <div className="tag-checks">
            {overview.tags.map(({ id, name }) => (
              <label key={id}>
                <input
                  type="checkbox"
                  checked={article.tagIds.includes(id)}
                  onChange={(event) =>
                    void save({
                      type: "assignTag",
                      articleId,
                      tagId: id,
                      included: event.target.checked,
                    })
                  }
                />{" "}
                {name}
              </label>
            ))}
          </div>
        ) : (
          <p className="catalog-hint">Create tags in the Tags section.</p>
        )}
      </fieldset>
      <fieldset disabled={busy}>
        <legend>Collections</legend>
        {overview.collections.length ? (
          <ul className="collection-checks">
            {overview.collections.map(({ id, name }) => {
              const included = article.collectionIds.includes(id);
              return (
                <li key={id}>
                  <label>
                    <input
                      type="checkbox"
                      checked={included}
                      onChange={(event) =>
                        void save({
                          type: "assignCollection",
                          articleId,
                          collectionId: id,
                          included: event.target.checked,
                        })
                      }
                    />{" "}
                    {name}
                  </label>
                  {included && (
                    <div>
                      <button
                        type="button"
                        className="icon-button"
                        title="Move earlier"
                        aria-label={`Move earlier in ${name}`}
                        onClick={() =>
                          void save({
                            type: "moveCollection",
                            articleId,
                            collectionId: id,
                            direction: "up",
                          })
                        }
                      >
                        <ArrowUp />
                      </button>
                      <button
                        type="button"
                        className="icon-button"
                        title="Move later"
                        aria-label={`Move later in ${name}`}
                        onClick={() =>
                          void save({
                            type: "moveCollection",
                            articleId,
                            collectionId: id,
                            direction: "down",
                          })
                        }
                      >
                        <ArrowDown />
                      </button>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        ) : (
          <p className="catalog-hint">
            Create collections in the Collections section.
          </p>
        )}
      </fieldset>
      <fieldset disabled={busy}>
        <legend>Series</legend>
        {suggestion && (
          <div className="catalog-suggestion">
            <span>
              Suggested series: {suggestion.name} · Part {suggestion.part}
            </span>
            <button
              type="button"
              className="button"
              onClick={() =>
                void save({ type: "confirmSuggestion", articleId })
              }
            >
              Confirm
            </button>
          </div>
        )}
        {article.series.map((member) => (
          <SeriesEntry
            key={`${member.seriesId}:${member.part}:${member.supplemental}`}
            member={member}
            articleId={articleId}
            save={save}
          />
        ))}
        {unassigned.length > 0 && (
          <label>
            Add to series
            <select
              value={addingSeries}
              onChange={(event) => setAddingSeries(event.target.value)}
            >
              <option value="">Choose a series</option>
              {unassigned.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {unassigned.find((item) => item.id === addingSeries) && (
          <SeriesEntry
            key={addingSeries}
            articleId={articleId}
            available={unassigned.find((item) => item.id === addingSeries)}
            save={save}
          />
        )}
        {!suggestion && !overview.series.length && (
          <p className="catalog-hint">Create a series in the Series section.</p>
        )}
      </fieldset>
    </div>
  );
}

function SeriesEntry({
  member,
  available,
  articleId,
  save,
}: {
  member?: SeriesMembership;
  available?: Named;
  articleId: string;
  save: Change;
}) {
  const [part, setPart] = useState(member?.part.toString() ?? "");
  const [supplemental, setSupplemental] = useState(
    member?.supplemental ?? false,
  );
  const id = member?.seriesId ?? available?.id;
  if (!id) return null;
  const valid =
    part !== "" &&
    Number.isInteger(Number(part)) &&
    Number(part) >= -2147483648 &&
    Number(part) <= 2147483647;
  return (
    <form
      className="series-entry"
      onSubmit={(event) => {
        event.preventDefault();
        if (valid)
          void save({
            type: "assignSeries",
            articleId,
            seriesId: id,
            part: Number(part),
            supplemental,
          });
      }}
    >
      <strong>{member?.name ?? available?.name}</strong>
      <label>
        Part
        <input
          type="number"
          min="-2147483648"
          max="2147483647"
          step="1"
          required
          value={part}
          onChange={(event) => setPart(event.target.value)}
        />
      </label>
      <label>
        <input
          type="checkbox"
          checked={supplemental}
          onChange={(event) => setSupplemental(event.target.checked)}
        />{" "}
        Supplemental
      </label>
      <button type="submit" className="button" disabled={!valid}>
        {member ? "Update part" : "Add part"}
      </button>
      {member && (
        <button
          type="button"
          className="button"
          onClick={() =>
            void save({
              type: "assignSeries",
              articleId,
              seriesId: id,
              part: null,
              supplemental: false,
            })
          }
        >
          Remove from series
        </button>
      )}
    </form>
  );
}
