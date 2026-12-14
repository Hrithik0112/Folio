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

const markdown = [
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

window.isTauri = true;
window.__TAURI_INTERNALS__ = {
  metadata: {
    currentWindow: { label: "main" },
    currentWebview: { label: "main", windowLabel: "main" },
  },
  transformCallback: () => ++callbacks,
  unregisterCallback() {},
  async invoke(name, args) {
    switch (name) {
      case "restore_vault":
        return {
          vault: { id: "test", name: "Fixture library", available: true },
          job: null,
        };
      case "plugin:event|listen":
        return ++callbacks;
      case "plugin:event|unlisten":
      case "import_status":
        return null;
      case "list_articles":
        return {
          articles: [{ ...article, status: position.status }],
          next: null,
          counts: [1, 1, 0, 0, 0],
        };
      case "get_reader_article":
        return {
          ...article,
          session: "session",
          markdown,
          assets,
          reading: position,
        };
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
const report = (detail) =>
  window.webkit.messageHandlers.readerSmoke.postMessage({ detail });

async function run() {
  report("Checking library and article rendering.");
  await until(() => find(".article-row"), "Library did not load");
  click(".article-row");
  await until(() => find(".reader-markdown h2"), "Markdown did not render");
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

  window.webkit.messageHandlers.readerSmoke.postMessage({
    passed: true,
    detail:
      "WKWebView passed: long Markdown, lazy local images, image zoom, outline, find, copy, typography, focus, and position restore.",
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
