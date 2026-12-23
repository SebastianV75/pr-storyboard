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
/** For what is in a stage of a narrow screen: its own line crosses it as it comes up. */
let covered: IntersectionObserver | undefined;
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
  // A piece arrives when its top is at 80% of the height of the window.
  observer = arrivals("-20%");
  // By 45% the line of a narrow stage is at its rest, or nearly: docs/LANDING.md, "By section".
  covered = arrivals("-55%");
}

function arrivals(below: string) {
  return new IntersectionObserver(
    (entries, own) => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        own.unobserve(target);
        leaving!.observe(target);
        pieces.get(target)?.play();
      }
    },
    { rootMargin: `0px 0px ${below} 0px` },
  );
}

/** Plays a piece once when `element` arrives. Returns what forgets it. */
export function arrive(element: Element, piece: Piece = marked(element)) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || element.getBoundingClientRect().top < innerHeight) return () => {};
  if (!observer) observe();
  pieces.set(element, piece);
  piece.wait();
  // As `WIDE` in lib/line.ts: wider than this, one line crosses the page between the stages.
  const own = !matchMedia("(width > 900px)").matches && element.closest("[data-stage]");
  (own ? covered : observer)!.observe(element);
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
  covered?.unobserve(element);
  leaving?.unobserve(element);
  pieces.delete(element);
}

/** Most pieces are CSS that reads `data-motion`: see styles/motion.css. */
function marked(element: Element): Piece {
  return {
    wait() {
      element.setAttribute("data-motion", "waiting");
      // Also when the list changes size before it arrives, with other rows than the first time.
      if (element.matches("[data-sort]")) new ResizeObserver(() => element.getAttribute("data-motion") === "waiting" && measure(element)).observe(element);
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
  // Where each row is laid out, whatever moves it for now.
  const boxes = rows.map(({ offsetTop, offsetHeight }) => ({ top: offsetTop, height: offsetHeight }));
  const gap = rows.length > 1 ? boxes[1].top - boxes[0].top - boxes[0].height : 0;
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
