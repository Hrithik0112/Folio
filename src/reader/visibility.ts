import { useEffect, useState } from "react";
import type { RefObject } from "react";

export function useNearViewport(
  target: RefObject<HTMLElement | null>,
  enabled = true,
) {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const element = target.current;
    if (!enabled || visible || !element) return;
    if (typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { root: element.closest(".reader-scroll"), rootMargin: "420px 0px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, [target, enabled, visible]);
  return visible;
}
