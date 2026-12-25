import type { ReactNode } from "react";
import { create } from "zustand";

import type { ImportProgress, Playlist } from "../lib/types";

export interface Toast {
  id: number;
  text: string;
  tone: "info" | "error";
  action?: { label: string; run: () => void };
}

export type MenuItem =
  | { type: "separator" }
  | {
      type?: "item";
      label: string;
      icon?: ReactNode;
      danger?: boolean;
      disabled?: boolean;
      run?: () => void;
      children?: MenuItem[];
    };

export type Dialog =
  | { type: "import"; paths: string[]; hasFolder: boolean; playlist: number | null }
  | {
      /** Lets the user point at a song in the library. */
      type: "findSong";
      title: string;
      query: string;
      run: (track: number) => Promise<unknown>;
    }
  | { type: "editTracks"; ids: number[] }
  | { type: "editPlaylist"; playlist: Playlist }
  | {
      type: "prompt";
      title: string;
      label: string;
      value: string;
      confirm: string;
      run: (value: string) => Promise<unknown>;
    }
  | {
      type: "confirm";
      title: string;
      text: string;
      confirm: string;
      danger?: boolean;
      /** An extra choice, passed to `run`. */
      option?: string;
      run: (option: boolean) => Promise<unknown>;
    };

interface UiStore {
  toasts: Toast[];
  dialog: Dialog | null;
  menu: { x: number; y: number; items: MenuItem[]; above?: number } | null;
  queueOpen: boolean;
  fileDrop: boolean;
  importing: ImportProgress | null;
  /** Changes when the search field should take the focus. */
  focusSearch: number;
}

export const useUi = create<UiStore>(() => ({
  toasts: [],
  dialog: null,
  menu: null,
  queueOpen: false,
  fileDrop: false,
  importing: null,
  focusSearch: 0,
}));

let nextToast = 1;

export function toast(text: string, options: Partial<Pick<Toast, "tone" | "action">> = {}): void {
  const id = nextToast++;
  const { tone = "info", action } = options;
  useUi.setState((s) => ({
    // The same message twice in a row says nothing new.
    toasts: [...s.toasts.filter((t) => t.text !== text), { id, text, tone, action }].slice(-4),
  }));
  setTimeout(() => dismissToast(id), tone === "error" || action ? 8000 : 3500);
}

export function dismissToast(id: number): void {
  useUi.setState((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function toastError(error: unknown): void {
  toast(errorText(error), { tone: "error" });
}

/** Runs an action and shows a message if it fails. */
export function attempt(action: Promise<unknown>, success?: string): Promise<boolean> {
  return action.then(
    () => {
      if (success) toast(success);
      return true;
    },
    (error) => {
      toastError(error);
      return false;
    },
  );
}

export function openDialog(dialog: Dialog): void {
  useUi.setState({ dialog, menu: null });
}

export function closeDialog(): void {
  useUi.setState({ dialog: null });
}

export function openMenu(event: { clientX: number; clientY: number }, items: MenuItem[]): void {
  useUi.setState({ menu: { x: event.clientX, y: event.clientY, items } });
}

/** Opens a menu below a button. */
export function openMenuBelow(element: Element, items: MenuItem[]): void {
  const box = element.getBoundingClientRect();
  openMenu({ clientX: box.left, clientY: box.bottom + 6 }, items);
}

/** Opens a menu above a button at the bottom of the window. */
export function openMenuAbove(element: Element, items: MenuItem[]): void {
  const box = element.getBoundingClientRect();
  useUi.setState({ menu: { x: box.left, y: box.top, items, above: box.top - 8 } });
}

export function closeMenu(): void {
  useUi.setState({ menu: null });
}

export function toggleQueue(): void {
  useUi.setState((s) => ({ queueOpen: !s.queueOpen }));
}

export function requestSearchFocus(): void {
  useUi.setState((s) => ({ focusSearch: s.focusSearch + 1 }));
}
