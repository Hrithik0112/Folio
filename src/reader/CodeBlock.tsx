import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { Check, Copy, WrapText } from "lucide-react";
import { copyReaderCode } from "../native";
import { useNearViewport } from "./visibility";
import type { highlight } from "./highlight";

export default function CodeBlock({
  text,
  language,
  block,
}: {
  text: string;
  language: string;
  block: string | undefined;
}) {
  const ref = useRef<HTMLPreElement>(null);
  const [tokens, setTokens] = useState<Awaited<ReturnType<typeof highlight>>>();
  const [wrap, setWrap] = useState(false);
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");
  const visible = useNearViewport(
    ref,
    Boolean(language) && text.length <= 30_000,
  );
  useEffect(() => {
    if (!visible || !language || text.length > 30_000) return;
    let active = true;
    void import("./highlight")
      .then(({ highlight }) => highlight(text, language))
      .then((output) => {
        if (active) setTokens(output);
      })
      .catch(() => {
        if (active) setTokens(null);
      });
    return () => {
      active = false;
    };
  }, [text, language, visible]);

  useEffect(() => {
    if (copy === "idle") return;
    const timer = window.setTimeout(() => setCopy("idle"), 2_000);
    return () => window.clearTimeout(timer);
  }, [copy]);

  return (
    <div className="reader-code">
      <div className="reader-code-tools" data-reader-ignore>
        <span>{language || "Code"}</span>
        <button
          className="icon-button"
          type="button"
          aria-label="Wrap code"
          aria-pressed={wrap}
          title="Wrap code"
          onClick={() => setWrap(!wrap)}
        >
          <WrapText />
        </button>
        <button
          className="icon-button"
          type="button"
          aria-label="Copy code"
          title="Copy code"
          onClick={() =>
            void copyReaderCode(text).then(
              () => setCopy("copied"),
              () => setCopy("failed"),
            )
          }
        >
          {copy === "copied" ? <Check /> : <Copy />}
        </button>
        <span className="sr-only" role="status">
          {copy === "copied"
            ? "Code copied"
            : copy === "failed"
              ? "Could not copy code"
              : ""}
        </span>
      </div>
      <pre
        ref={ref}
        className={wrap ? "code-wrap" : undefined}
        data-reader-block={block}
        tabIndex={0}
      >
        <code>
          {tokens
            ? tokens.map((line, row) => (
                <span key={row}>
                  {line.map((token, column) => (
                    <span
                      key={column}
                      className="syntax-token"
                      style={
                        {
                          "--syntax-light": token.light,
                          "--syntax-dark": token.dark,
                        } as CSSProperties
                      }
                    >
                      {token.content}
                    </span>
                  ))}
                  {row < tokens.length - 1 ? "\n" : ""}
                </span>
              ))
            : text}
        </code>
      </pre>
    </div>
  );
}
