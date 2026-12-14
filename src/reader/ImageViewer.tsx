import { useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import { Minus, Plus, X } from "lucide-react";
import type { OpenImage } from "./ReaderMarkdown";

export default function ImageViewer({
  image,
  close,
}: {
  image: OpenImage;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const viewport = useRef<HTMLDivElement>(null);
  const drag = useRef<{
    x: number;
    y: number;
    left: number;
    top: number;
  } | null>(null);
  const [zoom, setZoom] = useState<number | null>(null);
  const [fit, setFit] = useState(1);
  const scale = zoom ?? fit;

  useLayoutEffect(() => {
    const element = dialog.current;
    const area = viewport.current;
    if (!element || !area) return;
    element.showModal();
    area.focus();
    function resize() {
      if (!area) return;
      setFit(
        Math.min(
          1,
          Math.max(
            0.025,
            Math.min(
              (area.clientWidth - 24) / image.width,
              (area.clientHeight - 24) / image.height,
            ),
          ),
        ),
      );
    }
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(area);
    return () => {
      observer.disconnect();
      if (element.open) element.close();
    };
  }, [image.height, image.width]);

  function magnify(by: number) {
    setZoom(Math.min(4, Math.max(0.025, scale * by)));
  }
  function onKey(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === "+" || event.key === "=") {
      event.preventDefault();
      magnify(1.25);
    }
    if (event.key === "-") {
      event.preventDefault();
      magnify(0.8);
    }
    if (event.key === "0") {
      event.preventDefault();
      setZoom(null);
    }
  }
  function startDrag(event: PointerEvent<HTMLDivElement>) {
    const target = viewport.current;
    if (!target || event.button !== 0) return;
    drag.current = {
      x: event.clientX,
      y: event.clientY,
      left: target.scrollLeft,
      top: target.scrollTop,
    };
    target.setPointerCapture(event.pointerId);
  }
  function moveDrag(event: PointerEvent<HTMLDivElement>) {
    const target = viewport.current;
    const start = drag.current;
    if (target && start) {
      target.scrollLeft = start.left + start.x - event.clientX;
      target.scrollTop = start.top + start.y - event.clientY;
    }
  }

  return (
    <dialog
      ref={dialog}
      className="image-dialog"
      aria-label="Image viewer"
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
    >
      <div className="image-viewer">
        <header>
          <span title={image.alt}>{image.alt || "Image"}</span>
          <button
            type="button"
            className="button"
            aria-pressed={zoom === null}
            onClick={() => setZoom(null)}
          >
            Fit
          </button>
          <button
            type="button"
            className="button"
            aria-pressed={zoom === 1}
            onClick={() => setZoom(1)}
          >
            Original
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Zoom out"
            onClick={() => magnify(0.8)}
          >
            <Minus />
          </button>
          <output aria-label="Zoom level">{Math.round(scale * 100)}%</output>
          <button
            type="button"
            className="icon-button"
            aria-label="Zoom in"
            onClick={() => magnify(1.25)}
          >
            <Plus />
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Close image viewer"
            onClick={close}
          >
            <X />
          </button>
        </header>
        <div
          className="image-viewport"
          ref={viewport}
          tabIndex={0}
          aria-label="Pan image with arrow keys"
          onKeyDown={onKey}
          onPointerDown={startDrag}
          onPointerMove={moveDrag}
          onLostPointerCapture={() => {
            drag.current = null;
          }}
        >
          <div className="image-canvas">
            <img
              src={image.url}
              alt={image.alt}
              draggable={false}
              style={{
                width: image.width * scale,
                height: image.height * scale,
              }}
            />
          </div>
        </div>
      </div>
    </dialog>
  );
}
