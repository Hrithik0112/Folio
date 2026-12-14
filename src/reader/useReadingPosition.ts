import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { RefObject } from "react";
import type { ReaderArticle } from "../native";
import { saveReaderPosition } from "../native";
import { capturePosition, positionTop } from "./geometry";

export function useReadingPosition(
  article: ReaderArticle,
  scroll: RefObject<HTMLDivElement | null>,
  body: RefObject<HTMLDivElement | null>,
  layout: string,
  libraryStatus: ReaderArticle["reading"]["status"] | undefined,
  onStatus: () => void,
  onError: (failure: unknown) => void,
) {
  const latest = useRef(article.reading);
  const [status, setStatus] = useState(article.reading.status);
  const [progress, setProgress] = useState(article.reading.progress);
  const [activeHeading, setActiveHeading] = useState<string | null>(
    article.reading.anchor?.heading ?? null,
  );
  const timer = useRef(0);
  const frame = useRef(0);
  const expected = useRef<number | null>(null);
  const mounted = useRef(false);
  const pending = useRef(false);
  const started = useRef(article.reading.status === "reading");
  const gestureUntil = useRef(0);
  const writer = useRef(Promise.resolve());

  useEffect(() => {
    if (!libraryStatus || latest.current.status === libraryStatus) return;
    latest.current.status = libraryStatus;
    if (libraryStatus === "unread") {
      started.current = false;
      pending.current = false;
      window.clearTimeout(timer.current);
    }
    setStatus(libraryStatus);
  }, [libraryStatus]);

  const measure = useCallback(() => {
    if (!scroll.current || !body.current) return;
    const position = capturePosition(scroll.current, body.current);
    latest.current = { ...position, status: latest.current.status };
    setProgress(position.progress);
    setActiveHeading(position.anchor?.heading ?? null);
  }, [body, scroll]);

  const save = useCallback(
    (completed?: boolean) => {
      window.clearTimeout(timer.current);
      if (completed === undefined && !pending.current) return;
      pending.current = false;
      const { anchor, progress } = latest.current;
      const update = { anchor, progress, started: started.current, completed };
      writer.current = writer.current.then(async () => {
        try {
          const saved = await saveReaderPosition(article.session, update);
          const changed = latest.current.status !== saved.status;
          latest.current.status = saved.status;
          if (mounted.current) setStatus(saved.status);
          if (changed) onStatus();
        } catch (error) {
          if (mounted.current) onError(error);
        }
      });
    },
    [article.session, onError, onStatus],
  );

  const interact = useCallback(() => {
    started.current = true;
    pending.current = true;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => save(), 320);
  }, [save]);

  const place = useCallback(() => {
    if (!scroll.current || !body.current) return;
    scroll.current.scrollTop = positionTop(
      scroll.current,
      body.current,
      latest.current,
    );
    expected.current = scroll.current.scrollTop;
  }, [body, scroll]);

  useLayoutEffect(() => {
    if (layout) place();
  }, [layout, place]);
  useEffect(() => {
    mounted.current = true;
    const viewport = scroll.current;
    const content = body.current;
    const container = content?.closest(".reader-page");
    if (!viewport || !content || !container) return;
    const observer = new ResizeObserver(() => {
      if (performance.now() > gestureUntil.current) place();
    });
    observer.observe(viewport);
    observer.observe(container);
    const flush = () => save();
    const hidden = () => {
      if (document.visibilityState === "hidden") flush();
    };
    window.addEventListener("pagehide", flush);
    document.addEventListener("visibilitychange", hidden);
    return () => {
      mounted.current = false;
      observer.disconnect();
      window.removeEventListener("pagehide", flush);
      document.removeEventListener("visibilitychange", hidden);
      window.cancelAnimationFrame(frame.current);
      flush();
    };
  }, [body, scroll, place, save]);

  function onScroll() {
    const viewport = scroll.current;
    if (!viewport) return;
    if (
      expected.current !== null &&
      Math.abs(viewport.scrollTop - expected.current) < 1
    ) {
      expected.current = null;
      return;
    }
    expected.current = null;
    const intentional = performance.now() <= gestureUntil.current;
    window.cancelAnimationFrame(frame.current);
    frame.current = window.requestAnimationFrame(() => {
      measure();
      if (intentional) interact();
    });
  }

  function noteGesture() {
    gestureUntil.current = performance.now() + 300;
    expected.current = null;
  }

  const jump = useCallback(
    (top: number) => {
      if (!scroll.current) return;
      scroll.current.scrollTop = top;
      expected.current = scroll.current.scrollTop;
      measure();
      interact();
    },
    [scroll, measure, interact],
  );

  function mark(completed: boolean) {
    measure();
    save(completed);
  }

  return { status, progress, activeHeading, onScroll, noteGesture, jump, mark };
}
