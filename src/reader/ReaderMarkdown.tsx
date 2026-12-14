import { memo, useEffect, useMemo, useRef, useState } from "react";
import type { Components } from "react-markdown";
import Markdown from "react-markdown";
import remarkFrontmatter from "remark-frontmatter";
import remarkGfm from "remark-gfm";
import { ImageOff } from "lucide-react";
import { getReaderImage, openReaderLink } from "../native";
import type { ReaderArticle } from "../native";
import CodeBlock from "./CodeBlock";
import { imageReference, readerStructure, safeLink } from "./markdown";
import { useNearViewport } from "./visibility";

export type OpenImage = {
  url: string;
  alt: string;
  width: number;
  height: number;
};

let imageQueue = Promise.resolve();
function queuedImage(session: string, index: number, active: () => boolean) {
  const request = imageQueue.then(() =>
    active() ? getReaderImage(session, index) : null,
  );
  imageQueue = request.then(
    () => {},
    () => {},
  );
  return request;
}

function imageMime(bytes: Uint8Array) {
  if (bytes[0] === 0x89 && bytes[1] === 0x50) return "image/png";
  if (bytes[0] === 0xff && bytes[1] === 0xd8) return "image/jpeg";
  if (bytes[0] === 0x47 && bytes[1] === 0x49) return "image/gif";
  if (bytes[0] === 0x52 && bytes[1] === 0x49) return "image/webp";
  return "";
}

function ReaderImage({
  session,
  index,
  alt,
  block,
  open,
}: {
  session: string;
  index: number | undefined;
  alt: string;
  block: string | undefined;
  open: (image: OpenImage) => void;
}) {
  const wrapper = useRef<HTMLSpanElement>(null);
  const image = useRef<HTMLImageElement>(null);
  const visible = useNearViewport(wrapper, index !== undefined);
  const [url, setUrl] = useState("");
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!visible || index === undefined) return;
    let active = true;
    let blob = "";
    void queuedImage(session, index, () => active)
      .then((response) => {
        if (!active || !response) return;
        const bytes = new Uint8Array(response);
        const mime = imageMime(bytes);
        if (!mime) throw new Error("Unsupported image");
        blob = URL.createObjectURL(new Blob([bytes], { type: mime }));
        setUrl(blob);
      })
      .catch(() => {
        if (active) setFailed(true);
      });
    return () => {
      active = false;
      if (blob) URL.revokeObjectURL(blob);
    };
  }, [visible, index, session]);

  return (
    <span
      className="reader-image"
      ref={wrapper}
      data-reader-block={block}
      data-annotation-ignore
    >
      {url && !failed ? (
        <button
          type="button"
          className="reader-image-button"
          aria-label={alt ? `Enlarge ${alt}` : "Enlarge image"}
          onClick={() => {
            const element = image.current;
            if (element?.naturalWidth)
              open({
                url,
                alt,
                width: element.naturalWidth,
                height: element.naturalHeight,
              });
          }}
        >
          <img
            src={url}
            ref={image}
            alt={alt}
            decoding="async"
            onError={() => setFailed(true)}
          />
        </button>
      ) : (
        <span className="reader-image-placeholder">
          <ImageOff />{" "}
          {index === undefined || failed
            ? alt
              ? `Image unavailable · ${alt}`
              : "Image unavailable"
            : alt || "Loading image…"}
        </span>
      )}
    </span>
  );
}

const remarkPlugins = [remarkGfm, remarkFrontmatter];
const rehypePlugins = [readerStructure];

export default memo(function ReaderMarkdown({
  article,
  onImage,
  onHeading,
  onError,
}: {
  article: ReaderArticle;
  onImage: (image: OpenImage) => void;
  onHeading: (id: string) => void;
  onError: (error: unknown) => void;
}) {
  const images = useMemo(
    () =>
      new Map(
        article.assets.map(({ reference, index }) => [
          imageReference(reference),
          index,
        ]),
      ),
    [article.assets],
  );
  const components = useMemo<Components>(
    () => ({
      a: ({ href, node, children }) => {
        if (
          !href ||
          node?.children.some(
            (child) => child.type === "element" && child.tagName === "img",
          )
        )
          return <span>{children}</span>;
        return (
          <a
            href={href.startsWith("#") ? href : "#"}
            title={href.startsWith("#") ? undefined : href}
            onClick={(event) => {
              event.preventDefault();
              if (href.startsWith("#"))
                onHeading(imageReference(href.slice(1)));
              else void openReaderLink(href).catch(onError);
            }}
            onAuxClick={(event) => event.preventDefault()}
          >
            {children}
          </a>
        );
      },
      img: ({ src, alt, node }) => (
        <ReaderImage
          session={article.session}
          index={
            typeof src === "string"
              ? images.get(imageReference(src))
              : undefined
          }
          alt={alt ?? ""}
          block={String(node?.properties["data-reader-block"] ?? "")}
          open={onImage}
        />
      ),
      table: ({ children, node }) => (
        <div
          className="reader-table"
          role="group"
          aria-label="Scrollable table"
          tabIndex={0}
          data-reader-block={String(
            node?.properties["data-reader-block"] ?? "",
          )}
        >
          <table>{children}</table>
        </div>
      ),
      pre: ({ children, node }) => {
        const code = node?.children[0];
        if (code?.type !== "element" || code.tagName !== "code")
          return <pre>{children}</pre>;
        const value = code.children
          .map((child) => (child.type === "text" ? child.value : ""))
          .join("")
          .replace(/\n$/, "");
        const language =
          String(code.properties.className ?? "").match(
            /(?:^|\s)language-([\w+-]+)/,
          )?.[1] ?? "";
        return (
          <CodeBlock
            text={value}
            language={language}
            block={String(node?.properties["data-reader-block"] ?? "")}
          />
        );
      },
    }),
    [article.session, images, onError, onHeading, onImage],
  );
  return (
    <Markdown
      skipHtml
      remarkPlugins={remarkPlugins}
      rehypePlugins={rehypePlugins}
      urlTransform={(url, key) =>
        key === "src"
          ? images.has(imageReference(url))
            ? url
            : ""
          : safeLink(url)
      }
      components={components}
    >
      {article.markdown}
    </Markdown>
  );
});
