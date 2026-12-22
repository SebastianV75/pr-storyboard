import { useEffect, useRef } from "preact/hooks";
import type { RefObject } from "preact";

/** Where the seam starts, in percent. */
export const START = 50;

/** How long the seam takes to move by itself, in milliseconds. */
export const GLIDE = { move: 280, wipe: 320, back: 700 } as const;

export const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Moves the seam of the hero that holds `root`. */
export function useSeam(root: RefObject<HTMLElement | null>) {
  const range = useRef<HTMLInputElement>(null);
  const dragging = useRef(false);
  const split = useRef(START);
  const moving = useRef(0);

  // The seam runs through the whole hero, so its position is a variable on the hero and moving it
  // renders nothing again.
  function put(value: number) {
    const v = Math.min(100, Math.max(0, value));
    split.current = v;
    root.current?.closest<HTMLElement>("[data-hero]")?.style.setProperty("--split", `${v}%`);
    if (range.current) {
      range.current.value = String(Math.round(v));
      range.current.setAttribute("aria-valuetext", told(v));
    }
  }

  function settle() {
    cancelAnimationFrame(moving.current);
    root.current?.closest("[data-hero]")?.setAttribute("data-touched", "");
  }

  function glide(to: number, time: number = GLIDE.move) {
    settle();
    if (still()) return put(to);
    const from = split.current;
    const start = performance.now();
    const tick = (now: number) => {
      const p = Math.min(1, (now - start) / time);
      put(from + (to - from) * (1 - (1 - p) ** 3));
      if (p < 1) moving.current = requestAnimationFrame(tick);
    };
    moving.current = requestAnimationFrame(tick);
  }

  useEffect(() => () => cancelAnimationFrame(moving.current), []);

  return { range, dragging, split, put, settle, glide };
}

export type SeamControl = ReturnType<typeof useSeam>;

export function told(v: number) {
  const n = Math.round(v);
  return n === 0 ? "All after" : n === 100 ? "All before" : `${n}% before, ${100 - n}% after`;
}
