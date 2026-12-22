// What plays once when it comes into view: docs/LANDING.md, "Motion". One observer for the page, and
// the only place that asks for reduced motion on behalf of these pieces. A piece is complete from the
// start. Only what is still below the window is set back, so without scripts, with reduced motion or
// when somebody lands further down, nothing is missing.

export interface Piece {
  /** Goes back to where it starts. Nobody is looking. */
  wait(): void;
  play(): void;
  /** Jumps to its end. */
  finish(): void;
}

const pieces = new Map<Element, Piece>();
let observer: IntersectionObserver | undefined;
/** Tells when what is playing goes out of sight. */
let leaving: IntersectionObserver | undefined;

function observe() {
  const all = () => [...pieces.keys()].forEach(finish);
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  reduced.addEventListener("change", () => reduced.matches && all());
  addEventListener("beforeprint", all);
  leaving = new IntersectionObserver((entries) => {
    // A piece the line covers also counts as not intersecting, and it is still in view.
    for (const { target, isIntersecting, boundingClientRect: box } of entries)
      if (!isIntersecting && (box.bottom <= 0 || box.top >= innerHeight)) finish(target);
  });
  return new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        observer!.unobserve(target);
        leaving!.observe(target);
        pieces.get(target)?.play();
      }
    },
    // A piece arrives when its top is at 80% of the height of the window.
    { rootMargin: "0px 0px -20% 0px" },
  );
}

/** Plays a piece once when `element` arrives. Returns what forgets it. */
export function arrive(element: Element, piece: Piece = marked(element)) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || element.getBoundingClientRect().top < innerHeight) return () => {};
  observer ??= observe();
  pieces.set(element, piece);
  piece.wait();
  observer.observe(element);
  return () => forget(element);
}

/** Jumps to the end of a piece, played or not. */
export function finish(element: Element) {
  const piece = pieces.get(element);
  forget(element);
  piece?.finish();
}

function forget(element: Element) {
  observer?.unobserve(element);
  leaving?.unobserve(element);
  pieces.delete(element);
}

/** Most pieces are CSS that reads `data-motion`: see styles/motion.css. */
function marked(element: Element): Piece {
  return {
    wait() {
      if (element.matches("[data-sort]")) measure(element);
      element.setAttribute("data-motion", "waiting");
    },
    play: () => element.setAttribute("data-motion", "playing"),
    finish() {
      element.removeAttribute("data-motion");
      // A transition that is already running goes on without the attribute.
      for (const running of element.getAnimations({ subtree: true })) running.finish();
    },
  };
}

/** How far each row is from where it was. `data-was` is its place in the first order, from 0. */
function measure(list: Element) {
  const rows = [...list.children].filter((e): e is HTMLElement => e instanceof HTMLElement && "was" in e.dataset);
  const boxes = rows.map((row) => row.getBoundingClientRect());
  const gap = rows.length > 1 ? boxes[1].top - boxes[0].bottom : 0;
  let top = boxes[0]?.top ?? 0;
  for (const row of rows.toSorted((a, b) => Number(a.dataset.was) - Number(b.dataset.was))) {
    const at = rows.indexOf(row);
    row.style.setProperty("--from-row", `${top - boxes[at].top}px`);
    row.style.setProperty("--row", String(at));
    top += boxes[at].height + gap;
  }
}

/** Called once, by components/line/line.astro: every `data-arrive` of the page. */
export function startArrivals() {
  for (const element of document.querySelectorAll("[data-arrive]")) arrive(element);
}
