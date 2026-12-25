/** Everything that floats above the pages: menus, messages, drag feedback. */
import { ChevronRight, Import, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { useDrag } from "../state/drag";
import { useRoute } from "../state/nav";
import { usePlaylist } from "../state/library";
import { closeMenu, dismissToast, type MenuItem, useUi } from "../state/ui";
import { IconButton } from "./controls";

export function ContextMenu() {
  const menu = useUi((s) => s.menu);
  useEffect(() => {
    if (!menu) return;
    const onDown = (event: PointerEvent) => {
      if (!(event.target as Element).closest(".menu")) closeMenu();
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("blur", closeMenu);
    window.addEventListener("resize", closeMenu);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("blur", closeMenu);
      window.removeEventListener("resize", closeMenu);
    };
  }, [menu]);
  if (!menu) return null;
  return createPortal(
    <MenuPanel key={`${menu.x},${menu.y}`} items={menu.items} x={menu.x} y={menu.y} above={menu.above} root />,
    document.body,
  );
}

function MenuPanel({
  items,
  x,
  y,
  above,
  flipFrom,
  root,
  onBack,
}: {
  items: MenuItem[];
  x: number;
  y: number;
  /** The menu ends here instead of starting at `y`. */
  above?: number;
  /** Left edge of the parent menu, used when there is no room on the right. */
  flipFrom?: number;
  root?: boolean;
  onBack?: () => void;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: x, top: y, ready: false });
  const [child, setChild] = useState<{ index: number; box: DOMRect } | null>(null);

  useLayoutEffect(() => {
    const { offsetWidth: width, offsetHeight: height } = panel.current!;
    let left = x;
    if (x + width > window.innerWidth - 8) {
      left = flipFrom !== undefined ? flipFrom - width + 4 : window.innerWidth - width - 8;
    }
    const from = above === undefined ? y : above - height;
    const top = Math.max(8, Math.min(from, window.innerHeight - height - 8));
    setPlace({ left: Math.max(8, left), top, ready: true });
  }, [x, y, above, flipFrom]);
  useEffect(() => {
    // Take the focus so arrow keys work, and give it back afterwards.
    const before = document.activeElement as HTMLElement | null;
    if (root) panel.current?.focus();
    else panel.current?.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
    return () => {
      if (root) before?.focus?.({ preventScroll: true });
    };
  }, [root]);

  const buttons = () =>
    [...panel.current!.querySelectorAll<HTMLButtonElement>(":scope > button:not(:disabled)")];

  return (
    <>
      <div
        ref={panel}
        className="menu"
        role="menu"
        tabIndex={-1}
        style={{ left: place.left, top: place.top, visibility: place.ready ? "visible" : "hidden" }}
        onContextMenu={(event) => event.preventDefault()}
        onKeyDown={(event) => {
          event.stopPropagation();
          const list = buttons();
          const at = list.indexOf(document.activeElement as HTMLButtonElement);
          if (event.key === "ArrowDown") list[(at + 1) % list.length]?.focus();
          else if (event.key === "ArrowUp") list[(at <= 0 ? list.length : at) - 1]?.focus();
          else if (event.key === "ArrowRight" && list[at]?.ariaHasPopup) list[at].click();
          else if (event.key === "ArrowLeft") onBack?.();
          else if (event.key === "Escape") closeMenu();
          else return;
          event.preventDefault();
        }}
      >
        {items.map((item, index) => {
          if (item.type === "separator") return <hr key={index} />;
          const openChild = (element: Element) =>
            setChild({ index, box: element.getBoundingClientRect() });
          return (
            <button
              key={index}
              type="button"
              role="menuitem"
              className={item.danger ? "danger" : undefined}
              disabled={item.disabled}
              aria-haspopup={item.children ? "menu" : undefined}
              data-open={child?.index === index || undefined}
              onPointerEnter={(event) =>
                item.children ? openChild(event.currentTarget) : setChild(null)
              }
              onClick={(event) => {
                if (item.children) return openChild(event.currentTarget);
                closeMenu();
                item.run?.();
              }}
            >
              <span className="menu-icon">{item.icon}</span>
              <span className="menu-label">{item.label}</span>
              {item.children && <ChevronRight size={14} />}
            </button>
          );
        })}
      </div>
      {child && (
        <MenuPanel
          key={child.index}
          items={(items[child.index] as { children: MenuItem[] }).children}
          x={child.box.right - 2}
          y={child.box.top - 6}
          flipFrom={child.box.left}
          onBack={() => {
            buttons()[0]?.focus();
            setChild(null);
          }}
        />
      )}
    </>
  );
}

export function Toasts() {
  const toasts = useUi((s) => s.toasts);
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((toast) => (
        <div key={toast.id} className="toast" data-tone={toast.tone}>
          <span>{toast.text}</span>
          {toast.action && (
            <button
              type="button"
              className="toast-action"
              onClick={() => {
                toast.action!.run();
                dismissToast(toast.id);
              }}
            >
              {toast.action.label}
            </button>
          )}
          <IconButton icon={X} size={14} label="Dismiss" onClick={() => dismissToast(toast.id)} />
        </div>
      ))}
    </div>
  );
}

export function DragGhost() {
  const { payload, x, y, over } = useDrag();
  if (!payload) return null;
  return (
    <div
      className="drag-ghost"
      data-allowed={over ? "" : undefined}
      style={{ transform: `translate(${x + 14}px, ${y + 12}px)` }}
    >
      {payload.label}
    </div>
  );
}

/** Shown while files from Explorer are held over the window. */
export function FileDropOverlay() {
  const visible = useUi((s) => s.fileDrop);
  const route = useRoute();
  const playlist = usePlaylist(route.page === "playlist" ? route.id : -1);
  if (!visible) return null;
  return (
    <div className="file-drop">
      <div>
        <Import size={40} strokeWidth={1.6} />
        <strong>Drop to import</strong>
        <span>{playlist ? `The songs also go into “${playlist.name}”` : "Songs and whole folders work"}</span>
      </div>
    </div>
  );
}
