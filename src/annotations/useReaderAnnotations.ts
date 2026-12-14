import { useCallback, useEffect, useRef, useState } from "react";
import type { RefObject } from "react";
import { listAnnotations } from "../native";
import type { Annotation, AnnotationAnchor, AnnotationColor } from "../native";
import { marksFor } from "../reader/geometry";
import type { Mark } from "../reader/geometry";
import { articleText, locatePassage } from "./anchors";

type Selection = { anchor: AnnotationAnchor; x: number; y: number };
export type PassageRequest = { articleId: string; id: string };

export function useReaderAnnotations({
  vaultId,
  articleId,
  sourceHash,
  revision,
  body,
  wrap,
  scroll,
  jump,
  onError,
}: {
  vaultId: string;
  articleId: string;
  sourceHash: string;
  revision: number;
  body: RefObject<HTMLDivElement | null>;
  wrap: RefObject<HTMLDivElement | null>;
  scroll: RefObject<HTMLDivElement | null>;
  jump: (top: number) => void;
  onError: (error: unknown) => void;
}) {
  const [items, setItems] = useState<Annotation[] | null>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [layout, setLayout] = useState<{
    marks: (Mark & { color: AnnotationColor; id: string })[];
    ranges: Map<string, Range>;
    unresolved: Set<string>;
    items: Annotation[] | null;
    sourceHash: string;
  } | null>(null);
  const [jumpFailure, setJumpFailure] = useState("");
  const [targetId, setTargetId] = useState<string | null>(null);
  const previous = useRef<ReturnType<typeof articleText> | null>(null);

  useEffect(() => {
    let current = true;
    void listAnnotations(vaultId, articleId)
      .then((page) => {
        if (current) setItems(page.items);
      })
      .catch((error: unknown) => {
        if (current) {
          setItems([]);
          onError(error);
        }
      });
    return () => {
      current = false;
    };
  }, [vaultId, articleId, revision, onError]);

  const capture = useCallback((): Selection | null => {
    const content = body.current;
    const windowSelection = document.getSelection();
    if (!content || !windowSelection?.rangeCount || windowSelection.isCollapsed)
      return null;
    const range = windowSelection.getRangeAt(0);
    if (
      !content.contains(range.startContainer) ||
      !content.contains(range.endContainer)
    )
      return null;
    const anchor = (previous.current ??= articleText(content)).selected(
      range,
      sourceHash,
    );
    const rect = range.getBoundingClientRect();
    const viewport = scroll.current?.getBoundingClientRect();
    if (!anchor || !viewport) return null;
    return {
      anchor,
      x: Math.max(8, Math.min(window.innerWidth - 154, rect.left)),
      y: Math.max(
        viewport.top + 4,
        Math.min(viewport.bottom - 38, rect.top - 39),
      ),
    };
  }, [body, scroll, sourceHash]);

  useEffect(() => {
    const content = body.current;
    const container = wrap.current;
    const viewport = scroll.current;
    if (!content || !container || !viewport) return;
    previous.current = null;
    let timer = 0;
    const updateSelection = () => {
      if (!document.activeElement?.closest(".annotation-selection"))
        setSelection(capture());
    };
    function measure() {
      if (!content || !container) return;
      const ranges = new Map<string, Range>();
      const unresolved = new Set<string>();
      const marks: (Mark & { color: AnnotationColor; id: string })[] = [];
      if (items?.length) {
        const model = (previous.current ??= articleText(content));
        for (const item of items) {
          const match = locatePassage(
            model.text,
            sourceHash,
            item.anchor,
            model.headingAt,
          );
          const range = match && model.toRange(match);
          if (!range) unresolved.add(item.id);
          else {
            ranges.set(item.id, range);
            marks.push(
              ...marksFor([range], container, -1).map((mark) => ({
                ...mark,
                color: item.color,
                id: item.id,
              })),
            );
          }
        }
      }
      setLayout({ marks, ranges, unresolved, items, sourceHash });
      updateSelection();
    }
    const schedule = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(measure, 16);
    };
    const mutations = new MutationObserver(() => {
      previous.current = null;
      schedule();
    });
    mutations.observe(content, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    const resize = new ResizeObserver(schedule);
    resize.observe(content);
    resize.observe(container);
    resize.observe(viewport);
    document.addEventListener("selectionchange", updateSelection);
    viewport.addEventListener("scroll", updateSelection, { passive: true });
    measure();
    return () => {
      window.clearTimeout(timer);
      mutations.disconnect();
      resize.disconnect();
      document.removeEventListener("selectionchange", updateSelection);
      viewport.removeEventListener("scroll", updateSelection);
    };
  }, [body, wrap, scroll, items, capture, sourceHash]);

  const jumpTo = useCallback(
    (id: string) => {
      const viewport = scroll.current;
      if (
        !layout ||
        items === null ||
        layout.items !== items ||
        layout.sourceHash !== sourceHash ||
        !viewport
      )
        return false;
      const range = layout.ranges.get(id);
      if (!range) {
        setJumpFailure(
          "This highlight’s passage could not be located in this version.",
        );
        return true;
      }
      setJumpFailure("");
      setTargetId(id);
      const rect = range.getBoundingClientRect();
      jump(
        viewport.scrollTop +
          rect.top -
          viewport.getBoundingClientRect().top -
          viewport.clientHeight * 0.25,
      );
      viewport.focus({ preventScroll: true });
      return true;
    },
    [layout, items, sourceHash, scroll, jump],
  );

  return {
    selection,
    capture,
    layout,
    jumpTo,
    targetId,
    jumpFailure,
    clearFailure: () => setJumpFailure(""),
  };
}
