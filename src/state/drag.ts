/**
 * Drag and drop inside the app. It is built on pointer events, because file
 * drops from Explorer replace the browser's own drag and drop on Windows.
 */
import { type PointerEvent as ReactPointerEvent, useEffect, useRef } from "react";
import { create } from "zustand";

export type DragPayload =
  | { type: "tracks"; ids: number[]; label: string; from?: { playlist: number; entries: number[] } }
  | { type: "playlist"; id: number; label: string }
  | { type: "folder"; id: number; label: string }
  | { type: "tab"; id: string; label: string }
  | { type: "panel"; id: "sidebar" | "queue" | "player"; label: string }
  | { type: "queue"; uid: number; trackId: number; label: string };

export type DropPlace = "before" | "inside" | "after";

interface DropTarget {
  /** Which places on this element accept the payload. */
  accepts: (payload: DragPayload) => DropPlace[];
  drop: (payload: DragPayload, place: DropPlace) => void;
}

interface DragStore {
  payload: DragPayload | null;
  x: number;
  y: number;
  over: { id: string; place: DropPlace } | null;
}

export const useDrag = create<DragStore>(() => ({ payload: null, x: 0, y: 0, over: null }));

const targets = new Map<string, DropTarget>();
const START_DISTANCE = 6;
const SCROLL_EDGE = 56;

/** Makes an element a drop target. Spread the result onto it. */
export function useDropTarget(id: string, target: DropTarget) {
  const latest = useRef(target);
  latest.current = target;
  useEffect(() => {
    const entry: DropTarget = {
      accepts: (payload) => latest.current.accepts(payload),
      drop: (payload, place) => latest.current.drop(payload, place),
    };
    targets.set(id, entry);
    return () => {
      if (targets.get(id) === entry) targets.delete(id);
    };
  }, [id]);
  const place = useDrag((s) => (s.over?.id === id ? s.over.place : undefined));
  return { "data-drop": id, "data-over": place };
}

function findTarget(x: number, y: number, payload: DragPayload): DragStore["over"] {
  let element = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drop]");
  while (element) {
    const id = element.dataset.drop!;
    const places = targets.get(id)?.accepts(payload) ?? [];
    if (places.length > 0) {
      const box = element.getBoundingClientRect();
      // Panels stand side by side, everything else is stacked.
      const offset =
        payload.type === "panel" ? (x - box.left) / box.width : (y - box.top) / box.height;
      if (!places.includes("inside")) {
        const place = offset < 0.5 ? "before" : "after";
        return { id, place: places.includes(place) ? place : places[0] };
      }
      if (offset < 0.28 && places.includes("before")) return { id, place: "before" };
      if (offset > 0.72 && places.includes("after")) return { id, place: "after" };
      return { id, place: "inside" };
    }
    element = element.parentElement?.closest<HTMLElement>("[data-drop]");
  }
  return null;
}

/** Call from `onPointerDown`. The drag begins once the pointer moves enough. */
export function startDrag(
  event: ReactPointerEvent,
  makePayload: () => DragPayload | null,
  /** Where a drag cannot begin. */
  except = "button, a, input",
): void {
  if (event.button !== 0 || event.pointerType === "touch") return;
  if ((event.target as Element).closest(except)) return;
  const start = { x: event.clientX, y: event.clientY };
  let payload: DragPayload | null = null;
  let scrollTimer = 0;
  let pointer = start;

  const autoScroll = () => {
    scrollTimer = requestAnimationFrame(autoScroll);
    const scroller = document
      .elementFromPoint(pointer.x, pointer.y)
      ?.closest<HTMLElement>("[data-scroller]");
    if (!scroller) return;
    const box = scroller.getBoundingClientRect();
    const up = SCROLL_EDGE - (pointer.y - box.top);
    const down = SCROLL_EDGE - (box.bottom - pointer.y);
    if (up > 0) scroller.scrollTop -= up / 5;
    else if (down > 0) scroller.scrollTop += down / 5;
  };

  const move = (e: PointerEvent) => {
    pointer = { x: e.clientX, y: e.clientY };
    if (!payload) {
      if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < START_DISTANCE) return;
      payload = makePayload();
      if (!payload) return end();
      document.documentElement.dataset.dragging = "";
      autoScroll();
    }
    const over = findTarget(e.clientX, e.clientY, payload);
    useDrag.setState({ payload, x: e.clientX, y: e.clientY, over });
  };

  const end = () => {
    cancelAnimationFrame(scrollTimer);
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", end);
    window.removeEventListener("blur", end);
    window.removeEventListener("keydown", key, true);
    delete document.documentElement.dataset.dragging;
    useDrag.setState({ payload: null, over: null });
  };

  const up = () => {
    const { over } = useDrag.getState();
    const dropped = payload;
    if (dropped) {
      // The click that follows a drag must not also open or select something.
      const swallow = (e: MouseEvent) => {
        e.stopPropagation();
        e.preventDefault();
      };
      window.addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener("click", swallow, true), 0);
    }
    end();
    if (dropped && over) targets.get(over.id)?.drop(dropped, over.place);
  };

  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape" && payload) {
      e.stopPropagation();
      end();
    }
  };

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", end);
  window.addEventListener("blur", end);
  window.addEventListener("keydown", key, true);
}
