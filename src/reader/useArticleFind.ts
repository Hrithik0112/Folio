import { useCallback, useEffect, useRef, useState } from "react";
import type { RefObject } from "react";
import { marksFor, textMatches } from "./geometry";
import type { Mark } from "./geometry";

export function useArticleFind(
  open: boolean,
  query: string,
  scroll: RefObject<HTMLDivElement | null>,
  body: RefObject<HTMLDivElement | null>,
  wrap: RefObject<HTMLDivElement | null>,
  jump: (top: number) => void,
) {
  const matches = useRef<Range[]>([]);
  const selected = useRef(0);
  const [status, setStatus] = useState({
    count: 0,
    index: 0,
    marks: [] as Mark[],
  });

  const show = useCallback(
    (move: boolean, index: number) => {
      if (!wrap.current || !scroll.current) return;
      const count = matches.current.length;
      selected.current = count ? (index + count) % count : 0;
      const target = matches.current[selected.current];
      if (target && move) {
        const rect = target.getBoundingClientRect();
        const viewport = scroll.current.getBoundingClientRect();
        if (
          rect.top < viewport.top + 12 ||
          rect.bottom > viewport.bottom - 12
        ) {
          jump(
            scroll.current.scrollTop +
              rect.top -
              viewport.top -
              scroll.current.clientHeight * 0.26,
          );
        }
      }
      setStatus({
        count,
        index: selected.current,
        marks: marksFor(matches.current, wrap.current, selected.current),
      });
    },
    [jump, scroll, wrap],
  );

  const step = useCallback(
    (direction: number) => {
      show(true, selected.current + direction);
    },
    [show],
  );

  useEffect(() => {
    const content = body.current;
    if (!content || !open || !query.trim()) {
      matches.current = [];
      setStatus({ count: 0, index: 0, marks: [] });
      return;
    }
    let frame = 0;
    function scan(move: boolean) {
      if (!content) return;
      matches.current = textMatches(content, query);
      show(
        move,
        move
          ? 0
          : Math.min(selected.current, Math.max(0, matches.current.length - 1)),
      );
    }
    const timer = window.setTimeout(() => scan(true), 100);
    const schedule = () => {
      window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(() => scan(false));
    };
    const changes = new MutationObserver(schedule);
    changes.observe(content, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    const layout = new ResizeObserver(schedule);
    layout.observe(content);
    if (wrap.current) layout.observe(wrap.current);
    return () => {
      window.clearTimeout(timer);
      window.cancelAnimationFrame(frame);
      changes.disconnect();
      layout.disconnect();
    };
  }, [body, open, query, show, wrap]);

  return { ...status, step };
}
