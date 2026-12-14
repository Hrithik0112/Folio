/* Runs only inside the isolated WKWebView reader smoke test. */
const article = {
  id: "test-article",
  title: "Technical Reader",
  author: "Test author",
  minutes: 8,
  status: "unread",
  favorite: false,
  thumbnail: null,
  sourceUrl: null,
};

const assets = Array.from({ length: 12 }, (_, index) => ({
  reference: `./images/diagram%20${index}.png`,
  index,
}));

let markdown = [
  "# Technical Reader",
  "",
  "## Diagram",
  "",
  "| Name | Value |",
  "| --- | --- |",
  "| One | Two |",
  "",
  "```js",
  "const value = 3;",
  "```",
  "",
  ...Array.from({ length: 60 }, (_, index) => {
    const text =
      `Paragraph ${index}. This is a long technical article with repeated terms for reading and verification. `.repeat(
        3,
      );
    const image =
      index % 5 === 0
        ? `\n\n![Diagram ${index / 5}](${assets[index / 5].reference})`
        : "";
    return text + image + "\n";
  }),
  "## Diagram",
  "",
  "The ending contains a **cross** span search target.",
  "",
  "![Offline](https://example.invalid/not-requested.png)",
  "",
  ...Array.from(
    { length: 16 },
    () =>
      "An appendix paragraph after the second heading, to keep space below the current reading line. ".repeat(
        3,
      ) + "\n",
  ),
].join("\n");

const image =
  "iVBORw0KGgoAAAANSUhEUgAAAKAAAABgCAAAAAC/TCZFAAAA7klEQVR4nO3aWSKCARhA0burKGlSRMhQxkrKEEKm9VvC//A9dB++s45DSY4NOTblKMtRkWNLjqoc23LU5KjL0ZCjKUdLjh052nJ05NiVY0+Orhz7chzI0ZPjUI4jOY7l6MtxIsepHGdynMsxkGMox4Ucl3JcyXEtx40ct3KM5BjLMZHjTo6pHPdyzOSYy/Egx6McT3I8y7GQ40WOVzne5FjK8S7Hhxyfcqzk+JLjW44fOX7l+JNj3T+wSP7BqPyDUfkHo/IPRrHuH1gk/2BU/sGo/INR+Qej8g9G5R+Myj8YlX8wKv9gVP7BqPyDUf9s2wcelttI7gAAAABJRU5ErkJggg==";
let position = { status: "unread", progress: 0, anchor: null };
let copied = "";
let imageRequests = 0;
const requestedImages = new Set();
let callbacks = 0;
let favorite = false;
let tagIds = [];
let restoredPolicy = null;
let sourceHash = "initial-source";
let exportedHighlights = 0;
let highlights = [];
const eventCallbacks = new Map();
const listeners = new Map();
const tags = [{ id: "cloud", name: "Cloud systems", count: 1 }];
const searches = [];

window.isTauri = true;
window.__TAURI_INTERNALS__ = {
  metadata: {
    currentWindow: { label: "main" },
    currentWebview: { label: "main", windowLabel: "main" },
  },
  transformCallback(callback) {
    eventCallbacks.set(++callbacks, callback);
    return callbacks;
  },
  unregisterCallback() {},
  async invoke(name, args) {
    switch (name) {
      case "restore_vault":
        return {
          vault: { id: "test", name: "Fixture library", available: true },
          job: null,
        };
      case "plugin:event|listen":
        listeners.set(args.event, eventCallbacks.get(args.handler));
        return ++callbacks;
      case "plugin:event|unlisten":
      case "import_status":
        return null;
      case "create_backup":
        return { vaultName: "Fixture library", articles: 1, organizers: 1 };
      case "preview_restore":
        return {
          token: "preview-token",
          summary: { vaultName: "Fixture library", articles: 2, organizers: 1 },
          matched: 1,
          unmatched: 1,
          withExistingMetadata: 1,
        };
      case "restore_backup":
        restoredPolicy = args.policy;
        return 1;
      case "discard_restore":
        return null;
      case "rebuild_index":
        return {
          id: "rebuild",
          status: "completed",
          filesFound: 1,
          unreadableEntries: 0,
          rebuilding: true,
        };
      case "list_articles":
        return {
          articles: [{ ...article, status: position.status, favorite }],
          next: null,
          counts: [1, 1, 0, 0, 0],
        };
      case "organization_overview":
        return {
          topics: [],
          tags,
          collections: [],
          series: [],
          suggestions: [],
        };
      case "article_organization":
        return {
          topicId: null,
          tagIds,
          collectionIds: [],
          series: [],
          favorite,
          status: position.status,
          suggestion: null,
        };
      case "change_organization":
        if (args.change.type === "toggleFavorite") favorite = !favorite;
        if (args.change.type === "assignTag")
          tagIds = args.change.included ? [args.change.tagId] : [];
        if (args.change.type === "setStatus")
          position = { ...position, status: args.change.status };
        return null;
      case "search_articles": {
        searches.push(args.query);
        if (args.query === "slow") {
          await new Promise((resolve) => setTimeout(resolve, 400));
          return {
            hits: [
              { id: "slow", title: "Stale result", author: null, snippet: [] },
            ],
            next: null,
          };
        }
        return {
          hits: [
            {
              id: article.id,
              title: article.title,
              author: article.author,
              snippet: [
                { text: "Cloud systems", hit: true },
                { text: " <literal excerpt>", hit: false },
              ],
            },
          ],
          next: null,
        };
      }
      case "get_reader_article":
        return {
          ...article,
          session: "session",
          markdown,
          sourceHash,
          assets,
          reading: position,
        };
      case "list_annotations":
        return {
          items: highlights.filter(
            (item) =>
              (!args.articleId || item.articleId === args.articleId) &&
              `${item.title} ${item.note} ${item.anchor.quote}`
                .toLowerCase()
                .includes(args.query.trim().toLowerCase()),
          ),
          next: null,
        };
      case "change_annotation": {
        const update = args.update;
        if (update.type === "create") {
          highlights.push({
            ...update,
            id: "annotation",
            title: article.title,
            available: true,
          });
        } else if (update.type === "delete") {
          highlights = highlights.filter(({ id }) => id !== update.id);
        } else {
          highlights = highlights.map((item) =>
            item.id === update.id
              ? { ...item, note: update.note, color: update.color }
              : item,
          );
        }
        return null;
      }
      case "export_annotations":
        return ++exportedHighlights;
      case "get_reader_image":
        imageRequests++;
        requestedImages.add(args.index);
        return Uint8Array.from(atob(image), (byte) => byte.charCodeAt(0))
          .buffer;
      case "copy_reader_code":
        copied = args.text;
        return;
      case "save_reader_position":
        position = {
          ...args.update,
          status: args.update.completed
            ? "completed"
            : args.update.started
              ? "reading"
              : position.status,
        };
        return position;
      default:
        throw new Error(`Unexpected native request: ${name}`);
    }
  },
};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const find = (selector) => document.querySelector(selector);
const click = (selector) => find(selector).click();
function check(condition, message) {
  if (!condition) throw new Error(message);
}
async function until(predicate, message) {
  for (let attempt = 0; attempt < 60; attempt++) {
    if (predicate()) return;
    await sleep(80);
  }
  throw new Error(message);
}
function keyboard(key, options = {}) {
  window.dispatchEvent(new KeyboardEvent("keydown", { key, ...options }));
}
function typeIn(input, text) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(
    input,
    text,
  );
  input.dispatchEvent(new Event("input", { bubbles: true }));
}
const report = (detail) =>
  window.webkit.messageHandlers.readerSmoke.postMessage({ detail });

async function run() {
  report("Checking library and article rendering.");
  await until(() => find(".article-row"), "Library did not load");
  click('[aria-label="Library maintenance"]');
  await until(
    () => find(".maintenance-dialog[open]"),
    "Maintenance dialog did not open",
  );
  const maintenanceButton = (label) =>
    [...document.querySelectorAll(".maintenance-dialog button")].find(
      (button) => button.textContent.trim() === label,
    );
  maintenanceButton("Export backup").click();
  await until(
    () => find(".maintenance-notice")?.textContent.includes("Backup saved"),
    "Backup result was not shown",
  );
  maintenanceButton("Preview backup").click();
  await until(() => find(".restore-preview"), "Restore preview did not open");
  check(restoredPolicy === null, "The backup was applied before confirmation");
  check(
    find(".restore-preview").textContent.includes("1 unmatched"),
    "Preview did not report unmatched articles",
  );
  maintenanceButton("Restore metadata").click();
  await until(
    () => restoredPolicy === "keepExisting",
    "Restore did not default to keeping existing metadata",
  );
  await until(
    () => !maintenanceButton("Rebuild search").disabled,
    "Maintenance stayed busy after restore",
  );
  maintenanceButton("Rebuild search").click();
  await until(
    () =>
      !find(".maintenance-dialog") &&
      find(".status-bar")?.textContent.includes("Search rebuilt"),
    "Rebuild result was not shown",
  );
  keyboard("k", { metaKey: true });
  await until(
    () => find(".search-palette input"),
    "Command palette did not open from Cmd+K",
  );
  const search = find(".search-palette input");
  typeIn(search, "slow");
  await until(() => searches.includes("slow"), "Debounced search was not sent");
  typeIn(search, 'tag:"Cloud systems"');
  await until(
    () =>
      searches.includes('tag:"Cloud systems"') && find(".palette-snippet mark"),
    "Search did not render the newest highlighted results",
  );
  await sleep(470);
  check(
    !find(".palette-results").textContent.includes("Stale result"),
    "A stale search response replaced the results",
  );
  search.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
  );
  await until(() => find(".reader-markdown h2"), "Markdown did not render");
  keyboard("d", { metaKey: true });
  await until(
    () => find('[aria-label="Favorite article"][aria-pressed="true"]'),
    "Cmd+D did not favorite the article",
  );
  click('[aria-label="Organize article"]');
  await until(
    () => find(".tag-checks input"),
    "Article tags did not open in the organization dialog",
  );
  click(".tag-checks input");
  await until(
    () => tagIds.includes("cloud") && find(".tag-checks input").checked,
    "Tag assignment did not persist",
  );
  click('.organization-dialog [aria-label="Close dialog"]');
  check(find("#diagram-1"), "Duplicate headings did not get unique anchors");
  check(find(".reader-table table"), "The table was not rendered");
  check(
    imageRequests < assets.length,
    "Reader fetched every image before scrolling",
  );

  await until(
    () => find(".reader-image img")?.naturalWidth,
    "A local image did not render",
  );
  click(".reader-image-button");
  await until(() => find("dialog[open]"), "The image viewer did not open");
  const initialZoom = find(".image-viewer output").textContent;
  click('[aria-label="Zoom in"]');
  await until(
    () => find(".image-viewer output").textContent !== initialZoom,
    "Image zoom did not change",
  );
  click('[aria-label="Close image viewer"]');
  check(
    imageRequests > 0 && requestedImages.size > 0,
    "Reader never requested a local image",
  );
  click('[aria-label="Copy code"]');
  await until(
    () => copied === "const value = 3;",
    "Copy code did not send the original code",
  );

  report("Checking outline and find.");
  const reader = find(".reader-scroll");
  const atStart = reader.scrollTop;
  click('[aria-label="Article outline"]');
  await until(() => find(".reader-outline button"), "The outline did not open");
  const section = Array.from(
    document.querySelectorAll(".reader-outline button"),
  ).at(-1);
  section.click();
  await until(
    () => position.anchor?.heading === "diagram-1",
    "Outline did not jump to the second heading",
  );
  check(reader.scrollTop > atStart, "Outline did not scroll the article");

  keyboard("f", { metaKey: true });
  await until(
    () => find(".reader-find input"),
    "Find did not open from its shortcut",
  );
  const input = find(".reader-find input");
  check(document.activeElement === input, "Find input was not focused");
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(
    input,
    "cross span",
  );
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await until(
    () => find(".reader-find-marks .current"),
    "Find did not highlight a match across inline formatting",
  );
  click('[aria-label="Close find"]');

  report("Checking typography, focus, and saved reading position.");
  const before = parseFloat(getComputedStyle(find(".reader-page")).fontSize);
  keyboard("+", { metaKey: true });
  await until(
    () => parseFloat(getComputedStyle(find(".reader-page")).fontSize) > before,
    "Text size did not change",
  );
  keyboard("f", { metaKey: true, shiftKey: true });
  await until(() => find(".app--reader-focus"), "Focus mode did not open");
  keyboard("Escape");
  await until(
    () => !find(".app--reader-focus"),
    "Escape did not exit focus mode",
  );

  const headingTop = () =>
    find("#diagram-1").getBoundingClientRect().top -
    find(".reader-scroll").getBoundingClientRect().top;
  check(
    Math.abs(headingTop()) < 72,
    "Typography and focus changes lost the reading position",
  );
  click(".reader-status button");
  await until(
    () => position.status === "completed",
    "Mark read did not persist completion",
  );
  click('.nav-item[aria-current="page"]');
  await until(() => !find(".reader-markdown"), "The article did not close");
  click(".article-row");
  await until(
    () => find("#diagram-1") && Math.abs(headingTop()) < 72,
    "Reopening did not restore the anchor",
  );
  check(
    find(".reader-status button").textContent.includes("Completed"),
    "Reopening lost completion",
  );

  report("Checking highlight creation, jump, re-anchoring, and export.");
  const strong = find(".reader-markdown strong");
  const range = document.createRange();
  range.setStart(strong.firstChild, 0);
  range.setEnd(strong.nextSibling, " span".length);
  document.getSelection().removeAllRanges();
  document.getSelection().addRange(range);
  document.dispatchEvent(new Event("selectionchange"));
  await until(
    () => find(".annotation-selection"),
    "Selecting rendered text did not expose Add highlight",
  );
  click(".annotation-selection");
  await until(
    () => find(".annotation-editor[open]"),
    "Highlight editor did not open",
  );
  check(
    find(".annotation-editor blockquote").textContent === "cross span",
    "Highlight lost text across inline formatting",
  );
  const note = find(".annotation-editor textarea");
  Object.getOwnPropertyDescriptor(
    HTMLTextAreaElement.prototype,
    "value",
  ).set.call(note, "Important finding");
  note.dispatchEvent(new Event("input", { bubbles: true }));
  click(".annotation-editor button[type=submit]");
  await until(
    () =>
      highlights[0]?.note === "Important finding" &&
      find(".annotation-marks span"),
    "Highlight did not save and render",
  );
  report("Highlight saved and rendered. Checking library search and export.");
  keyboard("k", { metaKey: true });
  await until(
    () => find(".search-palette input"),
    "Library search did not open for annotation search",
  );
  typeIn(find(".search-palette input"), "important");
  Array.from(document.querySelectorAll(".search-palette button"))
    .find(
      (button) => button.textContent.trim() === "Search highlights and notes",
    )
    .click();
  await until(
    () => find(".annotation-note")?.textContent === "Important finding",
    "The note was not searchable from the command palette",
  );
  const annotationButton = (label) =>
    Array.from(document.querySelectorAll(".annotation-library button")).find(
      (button) => button.textContent.trim() === label,
    );
  annotationButton("Edit").click();
  await until(
    () => find(".annotation-editor[open]"),
    "The saved highlight could not be edited",
  );
  const color = find(".annotation-editor select");
  color.value = "green";
  color.dispatchEvent(new Event("change", { bubbles: true }));
  click(".annotation-editor button[type=submit]");
  await until(
    () =>
      !find(".annotation-editor") &&
      find(".annotation-list blockquote")?.dataset.color === "green",
    "The edited highlight color was not saved",
  );
  annotationButton("Export Markdown").click();
  await until(
    () =>
      exportedHighlights === 1 &&
      find(".annotation-status")?.textContent === "Exported 1 highlight.",
    "Highlight export did not report completion",
  );
  annotationButton("Go to passage").click();
  await until(
    () => find(".annotation-marks [data-target]"),
    "Go to passage did not target the annotation",
  );

  report("Highlight search, export, and jump passed. Checking file edits.");
  markdown = markdown.replace(
    "The ending contains",
    "Extra sentences. The ending contains",
  );
  sourceHash = "edited-source";
  listeners.get("library:changed")({
    payload: { vaultId: "test", available: true },
  });
  await until(
    () =>
      find(".reader-markdown")?.textContent.includes("Extra sentences") &&
      find(".annotation-marks span"),
    "Highlight did not re-anchor after an external edit",
  );
  markdown = markdown.replace("**cross** span", "replaced wording");
  sourceHash = "removed-passage";
  listeners.get("library:changed")({
    payload: { vaultId: "test", available: true },
  });
  await until(
    () =>
      find(".reader-markdown")?.textContent.includes("replaced wording") &&
      !find(".annotation-marks span"),
    "Removed text still appeared highlighted",
  );
  click('[aria-label="Article highlights"]');
  await until(
    () =>
      find(".annotation-status")?.textContent.includes(
        "Passage could not be located",
      ),
    "The removed passage was not flagged",
  );
  annotationButton("Delete").click();
  const confirm = () =>
    Array.from(document.querySelectorAll("dialog[open] button")).find(
      (button) => button.textContent.trim() === "Delete highlight",
    );
  await until(confirm, "Deleting a highlight did not ask for confirmation");
  confirm().click();
  await until(
    () =>
      !highlights.length &&
      find(".annotation-status")?.textContent === "Highlight deleted.",
    "Highlight deletion did not update the library",
  );

  window.webkit.messageHandlers.readerSmoke.postMessage({
    passed: true,
    detail:
      "WKWebView passed: backup and restore preview, search rebuild, keyboard search, organization, reading, and highlights.",
  });
}

window.addEventListener("load", () => {
  run().catch((error) => {
    window.webkit.messageHandlers.readerSmoke.postMessage({
      passed: false,
      detail: error.message,
    });
  });
});
