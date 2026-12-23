import { told } from "@/lib/told";

// The line of the page, as docs/LANDING.md describes it. Sections only declare where it rests, with
// `data-rest`, and their stages start from `--split`. On a wide screen one line crosses the window and goes
// from rest to rest with the scroll. On a narrow one each stage has its own, which also follows the
// scroll. With reduced motion each stage has its own too, and it only moves when dragged. Without
// scripts, all of them stand at their rest.
//
// This is the only scroll listener and the only frame loop of the page. Nothing runs while nothing moves.

/** The `shared:` variant in styles/tokens.css asks the same. */
const WIDE = "(width > 900px)";
const REDUCED = "(prefers-reduced-motion: reduce)";

/** How long the line takes when it moves by itself, in milliseconds. */
const TIME = { wipe: 320, back: 700 };
/** `--ease-develop` in styles/tokens.css. */
const DEVELOP = [0.3, 0, 0.1, 1] as const;
/** How long the handle takes to go to another stage. */
const HANDLE = 180;

/** The shared line travels while the top of the next section goes from here, in window heights... */
const TRAVEL = 0.92;
/** A line of its own starts here instead, and comes from this far to the right. */
const ENTER = { top: 0.85, split: 88 };
/** ...to this much higher. */
const LENGTH = 0.5;
/** On a narrow screen the first stage is in view from the start, so it goes on to `split` in these pixels. */
const FIRST = { split: 30, scroll: 320 };
/** The line leaves while the top of Expect goes from the first to the second, in window heights. */
const LEAVE = [0.92, 0.6];

/** What the visitor moved fades as they scroll this many pixels. */
const FADE = 220;
/** One press of an arrow key, in percent. */
const STEP = 4;
/** A finger has to go this far sideways to move the line, in pixels. */
const SIDEWAYS = 6;
/** With less of a stage in view, the handle hides. */
const ROOM = 56;

const clamp = (v: number, min = 0, max = 100) => Math.min(max, Math.max(min, v));
const along = (v: number, [from, to]: readonly number[]) => clamp((v - from) / (to - from), 0, 1);
const between = (from: number, to: number, p: number) => from + (to - from) * p;
const smooth = (p: number) => p * p * (3 - 2 * p);

/** A CSS curve, for what CSS can't move. */
function curve(p: number, [x1, y1, x2, y2]: readonly number[]) {
  const bezier = (t: number, a: number, b: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  let [low, high] = [0, 1];
  for (let i = 0; i < 20; i++) {
    const t = (low + high) / 2;
    if (bezier(t, x1, x2) < p) low = t;
    else high = t;
  }
  return bezier(low, y1, y2);
}

const splitOf = (e: Element) => parseFloat(getComputedStyle(e).getPropertyValue("--split"));
/** Moves only the two layers that change. `--split` would recalculate everything inside the stage. */
function moveTo(e: HTMLElement, x: number) {
  const [clip, move] = ["clip", "move"].map((name) => e.querySelector<HTMLElement>(`[data-line-${name}]`));
  if (clip) clip.style.clipPath = `inset(0 0 0 ${x}%)`;
  if (move) move.style.translate = `${x}%`;
}
const sliderOf = (e: Element) => e.querySelector<HTMLInputElement>("[data-line-slider]");

/** A position that follows the scroll, and what moves it away from there. */
class Track {
  /** Where the line would be without the visitor, and where it is. */
  route = 0;
  x = 0;
  /** What the visitor moved. */
  private offset = 0;
  private pull: { to: number; from: number; until: number; amount: number; time: number; start: number; done: (whole: boolean) => void } | null = null;

  /** Places the line. True if it is still moving by itself. */
  at(route: number, now: number, scrolled: number, held?: number) {
    this.route = route;
    this.offset = held === undefined ? this.offset * Math.exp(-scrolled / FADE) : held - route;
    this.x = clamp(route + this.offset);
    if (!this.pull) return false;
    const { to, from, until, time, start, done } = this.pull;
    const p = clamp((now - start) / time, 0, 1);
    this.pull.amount = between(from, until, curve(p, DEVELOP));
    this.x = between(this.x, to, this.pull.amount);
    if (p < 1) return true;
    // Held at the end until the next pull, or gone.
    if (until === 0) this.pull = null;
    done(true);
    return false;
  }

  /** Something is taking it to one side, or holds it there. */
  get taken() {
    return this.pull?.until === 1;
  }

  /** Takes the line towards `to`: with 1 all the way, with 0 back to its place. It goes on from where it is. */
  take(to: number, until: 0 | 1, time: number) {
    const from = this.pull?.amount ?? 0;
    this.pull?.done(false);
    return new Promise<boolean>((done) => {
      this.pull = { to, from, until, amount: from, time, start: performance.now(), done };
    });
  }

  /** Puts the line there, for the visitor. What was moving it stops. */
  put(x: number) {
    this.stop();
    this.x = clamp(x);
    this.offset = this.x - this.route;
  }

  stop() {
    const { pull } = this;
    this.pull = null;
    pull?.done(false);
  }

  reset() {
    this.stop();
    this.offset = 0;
  }
}

class Section {
  own = new Track();
  constructor(
    readonly host: HTMLElement,
    private found: HTMLElement,
  ) {}

  /** An island can draw another one at any time, so nothing inside the section is kept for good. */
  get replaced() {
    return !this.found.isConnected;
  }
  get stage() {
    if (this.replaced) this.found = this.host.querySelector<HTMLElement>("[data-stage]") ?? this.found;
    return this.found;
  }
  get slider() {
    return sliderOf(this.stage);
  }
  /** What appears when the line uncovers it. */
  get marks() {
    return [...this.stage.querySelectorAll<HTMLElement>("[data-mark]")];
  }
}

class Line {
  private sections: Section[] = [];
  private wide = matchMedia(WIDE);
  private reduced = matchMedia(REDUCED);
  private slider: HTMLInputElement | null;
  private grip: HTMLElement | null;
  private shared = false;
  /** What the line leaves before. */
  private expect = document.querySelector("#expect");
  private track = new Track();
  /** The opening, while it runs. It is CSS: see styles/motion.css. */
  private opening: Animation[] = [];
  private held: { id: number; section: Section | null; grab: number; at: number; from: [number, number] | null } | null = null;
  private current: Section | null = null;
  /** The section that asked for a wipe, what moves for it, and how many asked. */
  private wiping: { section: Section; track: Track; covered: Promise<boolean>; asked: number } | null = null;
  private handle = { y: 0, shift: 0, start: 0 };
  private scrolled = scrollY;
  private next = 0;

  constructor(private root: HTMLElement) {
    this.slider = sliderOf(root);
    this.grip = root.querySelector<HTMLElement>("[data-line-move] span");
    for (const host of document.querySelectorAll<HTMLElement>("[data-rest]")) {
      const stage = host.querySelector<HTMLElement>("[data-stage]");
      if (stage) this.sections.push(new Section(host, stage));
    }
    if (!this.sections.length) {
      root.style.display = "none";
      return;
    }
    this.opening = [root, this.sections[0]?.stage].flatMap((e) => e?.getAnimations() ?? []).filter((a) => (a as CSSAnimation).animationName === "open");
    // Until it ends, nothing else moves the line.
    for (const animation of this.opening) animation.finished.then(() => this.schedule(), () => {});
    // It only opens at the top.
    if (scrollY > 2) this.endOpening();
    for (const media of [this.wide, this.reduced]) media.addEventListener("change", () => this.mode());
    addEventListener("scroll", () => this.schedule(), { passive: true });
    addEventListener("resize", () => this.schedule());
    // Something above can grow, such as an answer that arrives.
    new ResizeObserver(() => this.schedule()).observe(document.body);
    // An island can draw a stage or a mark again, and those start from the rest. A stage goes to the
    // line before it is painted.
    const drawn = new MutationObserver(() => {
      for (const section of this.sections) if (section.replaced && !this.isOpening()) moveTo(section.stage, this.trackOf(section).x);
      this.schedule();
    });
    for (const { host } of this.sections) drawn.observe(host, { childList: true, subtree: true });
    // Nothing is drawn in a tab nobody sees, so a wipe would wait there.
    document.addEventListener("visibilitychange", () => document.hidden && this.wiping?.track.stop());
    document.addEventListener("pointerdown", (e) => this.press(e));
    document.addEventListener("pointermove", (e) => this.drag(e));
    for (const end of ["pointerup", "pointercancel", "lostpointercapture"] as const) document.addEventListener(end, (e) => this.held?.id === e.pointerId && this.letGo());
    // A picture inside a stage would start its own drag.
    document.addEventListener("dragstart", (e) => this.sections.some(({ stage }) => stage.contains(e.target as Node)) && e.preventDefault());
    document.addEventListener("input", (e) => this.slide(e));
    document.addEventListener("keydown", (e) => this.key(e));
    this.shared = this.isShared();
    this.schedule();
  }

  private isShared() {
    return this.wide.matches && !this.reduced.matches && this.sections.length > 0;
  }

  private mode() {
    this.shared = this.isShared();
    this.endOpening();
    this.letGo();
    this.track.reset();
    for (const { own } of this.sections) own.reset();
    this.schedule();
  }

  private isOpening() {
    return this.opening.some((a) => a.playState === "running");
  }

  private trackOf(section: Section | null) {
    return this.shared || !section ? this.track : section.own;
  }

  /** Ends the opening. With a track, the line goes on from where it is. */
  private endOpening(track?: Track) {
    const running = this.opening.filter((a) => a.playState === "running");
    this.opening = [];
    if (!running.length) return;
    const x = splitOf(this.sections[0].stage);
    for (const animation of running) animation.cancel();
    track?.put(x);
  }

  private schedule() {
    this.next ||= requestAnimationFrame((now) => this.draw(now));
  }

  private draw(now: number) {
    this.next = 0;
    const by = Math.abs(scrollY - this.scrolled);
    this.scrolled = scrollY;
    if (by) this.endOpening(this.trackOf(this.sections[0]));
    const opening = this.isOpening();

    // Everything is read first and written after.
    const height = innerHeight;
    const boxes = this.sections.map(({ host, stage }) => ({ host: host.getBoundingClientRect(), stage: stage.getBoundingClientRect() }));
    const seen = this.sections.filter((_, i) => boxes[i].stage.bottom > 0 && boxes[i].stage.top < height);
    // A mark is uncovered once the line leaves more than half of it on its side.
    const marks = seen.flatMap(({ marks }) =>
      marks.map((mark) => {
        const { left, width } = mark.getBoundingClientRect();
        return { mark, middle: left + width / 2 };
      }),
    );
    const held = this.held && !this.held.from ? this.held : null;
    let moving = this.shared ? this.drawShared(now, by, height, boxes, held?.at) : this.drawOwn(now, by, height, boxes, held);

    // Out of sight a wipe goes to its end. The shared line may be over another section, so it glides back.
    if (this.wiping?.track.taken) {
      const { section, track } = this.wiping;
      if (!seen.includes(section) || (this.shared && section !== this.current)) {
        if (this.shared) void track.take(100, 0, TIME.back);
        else track.stop();
        moving = true;
      }
    }

    for (const section of seen) {
      const { x } = this.trackOf(section);
      if (section !== this.sections[0] || !opening) moveTo(section.stage, x);
      if (!this.shared) tell(section.slider, x);
      const { left, width } = boxes[this.sections.indexOf(section)].stage;
      for (const { mark, middle } of marks) if (section.stage.contains(mark)) mark.toggleAttribute("data-covered", middle < left + (width * x) / 100);
    }
    if (moving) this.schedule();
  }

  /** One line per stage. */
  private drawOwn(now: number, by: number, height: number, boxes: { stage: DOMRect }[], held: { section: Section | null; at: number } | null) {
    const still = this.reduced.matches;
    let moving = false;
    this.sections.forEach((section, i) => {
      const rest = splitOf(section.host);
      const { top } = boxes[i].stage;
      const start = Math.min(ENTER.top * height, top + scrollY);
      const route = still
        ? rest
        : i === 0
          ? between(rest, FIRST.split, along(scrollY, [0, FIRST.scroll]))
          : between(ENTER.split, rest, smooth(along(top, [start, start - LENGTH * height])));
      moving = section.own.at(route, now, still ? 0 : by, held?.section === section ? held.at : undefined) || moving;
    });
    return moving;
  }

  /** One line for all of them, and its handle. */
  private drawShared(now: number, by: number, height: number, boxes: { host: DOMRect; stage: DOMRect }[], held?: number) {
    const end = boxes.at(-1)!.host.bottom;
    const leaving = this.expect?.getBoundingClientRect().top ?? end;
    const route = boxes.reduce((x, { host: { top } }, i) => {
      const rest = Number(this.sections[i].host.dataset.rest);
      // A section in view when the page opens starts from there, so the first rest is always seen.
      const start = Math.min(TRAVEL * height, top + scrollY);
      return i === 0 ? rest : between(x, rest, smooth(along(top, [start, start - LENGTH * height])));
    }, 0);
    let moving = this.track.at(route, now, by, held);

    // The handle stands in the middle of what can be seen of the stage nearest to the middle.
    let nearest = Infinity;
    let y = height / 2;
    let current: Section | null = null;
    boxes.forEach(({ stage }, i) => {
      const [top, bottom] = [Math.max(0, stage.top), Math.min(height, stage.bottom)];
      const away = Math.max(stage.top - height / 2, height / 2 - stage.bottom, 0);
      if (bottom - top < ROOM || away >= nearest) return;
      nearest = away;
      y = (top + bottom) / 2;
      current = this.sections[i];
    });
    if (current && this.current && current !== this.current) this.handle = { y, shift: this.handle.y - y, start: now };
    this.root.toggleAttribute("data-idle", !current);
    this.current = current ?? this.current;
    const p = clamp((now - this.handle.start) / HANDLE, 0, 1);
    this.handle.y = y + this.handle.shift * (1 - p) ** 3;
    if (p < 1 && this.handle.shift) moving = true;

    // As with the rests, what is already higher when the page opens starts from there.
    const from = Math.min(LEAVE[0] * height, leaving + scrollY);
    const gone = along(leaving, [from, from - (LEAVE[0] - LEAVE[1]) * height]);
    const { style } = this.root;
    // It stops where the last section with a rest does, so it never crosses what has none.
    style.clipPath = end < height ? `inset(0 0 ${height - end}px)` : "";
    if (!this.isOpening()) moveTo(this.root, this.track.x);
    if (this.grip) this.grip.style.translate = `-50% calc(${this.handle.y}px - 50%)`;
    style.opacity = String(1 - gone);
    // Out of sight, it is out of the tab order too.
    style.visibility = gone === 1 || end <= 0 ? "hidden" : "";
    tell(this.slider, this.track.x);
    return moving;
  }

  private put(section: Section | null, x: number) {
    this.endOpening(this.trackOf(section));
    this.trackOf(section).put(x);
    this.schedule();
    // A section in the middle of something, such as a wipe, may want to end it.
    (section ?? this.current)?.stage.dispatchEvent(new CustomEvent("line-taken", { bubbles: true }));
  }

  private press(e: PointerEvent) {
    const target = e.target as Element;
    if (this.held || e.button !== 0) return;
    const handle = this.root.contains(target) || target.closest("[data-line-move]") !== null;
    if (!handle && target.closest("a, button, input, textarea, select, label, summary, [contenteditable]")) return;
    const section = this.sections.find(({ stage }) => stage.contains(target)) ?? null;
    if (!handle && !section) return;
    (section?.stage ?? target).setPointerCapture(e.pointerId);
    this.held = {
      id: e.pointerId,
      section,
      grab: 0,
      at: 0,
      // A finger may be starting to scroll, so it waits for a sideways move.
      from: e.pointerType === "touch" ? [e.clientX, e.clientY] : null,
    };
    // The handle stays under the pointer where it was grabbed.
    if (handle) {
      const holder = section?.stage ?? this.root;
      this.held.grab = (this.isOpening() ? splitOf(holder) : this.trackOf(section).x) - this.under(e);
      holder.setAttribute("data-held", "");
    }
    if (!this.held.from) this.follow(e);
  }

  private drag(e: PointerEvent) {
    if (this.held?.id !== e.pointerId) return;
    // It was let go where the page couldn't hear it.
    if (e.buttons === 0) return this.letGo();
    if (this.held.from) {
      const [dx, dy] = [e.clientX - this.held.from[0], e.clientY - this.held.from[1]].map(Math.abs);
      if (dx < SIDEWAYS || dx < dy) return;
      this.held.from = null;
    }
    this.follow(e);
  }

  private follow(e: PointerEvent) {
    this.held!.at = clamp(this.under(e) + this.held!.grab);
    this.put(this.held!.section, this.held!.at);
  }

  private letGo() {
    (this.held?.section?.stage ?? this.root).removeAttribute("data-held");
    this.held = null;
  }

  /** Where the pointer is, in percent of what the line crosses. */
  private under(e: PointerEvent) {
    const box = (this.held?.section?.stage ?? this.root).getBoundingClientRect();
    return ((e.clientX - box.left) / box.width) * 100;
  }

  private sectionOf(slider: Element) {
    return this.sections.find((s) => s.slider === slider) ?? null;
  }

  private slide(e: Event) {
    const slider = e.target as HTMLInputElement;
    if (!slider.matches("[data-line-slider]")) return;
    slider.removeAttribute("aria-valuetext");
    this.put(this.sectionOf(slider), Number(slider.value));
  }

  private key(e: KeyboardEvent) {
    const slider = e.target as Element;
    const by = { ArrowLeft: -STEP, ArrowDown: -STEP, ArrowRight: STEP, ArrowUp: STEP }[e.key];
    // With these the browser does something else, such as going back.
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (!by || !slider.matches("[data-line-slider]")) return;
    e.preventDefault();
    const section = this.sectionOf(slider);
    this.endOpening(this.trackOf(section));
    this.put(section, this.trackOf(section).x + by);
  }

  async wipe(from: Element | null, swap: () => void, signal?: AbortSignal) {
    if (signal?.aborted) return;
    const section = this.sections.find(({ host }) => host.contains(from));
    const box = section?.stage.getBoundingClientRect();
    const seen = box && box.bottom > 0 && box.top < innerHeight && !document.hidden;
    // The shared line belongs to the stage in the middle: for another one, it would move for no reason.
    if (!section || !seen || this.held || this.reduced.matches || (this.shared && section !== this.current)) return swap();
    const track = this.trackOf(section);
    this.endOpening(track);
    // One more on the way there shares the wipe. On the way back, the line turns around.
    if (!this.wiping || this.wiping.track !== track || !track.taken) this.wiping = { section, track, covered: track.take(100, 1, TIME.wipe), asked: 0 };
    const { wiping } = this;
    wiping.asked++;
    this.schedule();
    const cancel = () => {
      if (--wiping.asked > 0) return;
      track.stop();
      this.schedule();
    };
    signal?.addEventListener("abort", cancel);
    const covered = await wiping.covered;
    if (!signal?.aborted) swap();
    if (covered && !signal?.aborted && track.taken) {
      const back = track.take(100, 0, TIME.back);
      this.schedule();
      await back;
    }
    signal?.removeEventListener("abort", cancel);
    if (this.wiping === wiping && !track.taken) this.wiping = null;
  }
}

function tell(slider: HTMLInputElement | null, x: number) {
  const value = String(Math.round(x));
  if (!slider || (slider.value === value && slider.hasAttribute("aria-valuetext"))) return;
  slider.value = value;
  slider.setAttribute("aria-valuetext", told(x));
}

let line: Line | undefined;

/** Called once, by components/line/line.astro. */
export function startLine(root: HTMLElement) {
  line ??= new Line(root);
}

/**
 * Takes the line to the right, calls `swap` while nothing of the right side shows, and brings it back.
 * `from` is anything inside the section that asks. If the visitor takes the line on the way, `swap` is
 * called at once, and also if the section goes out of sight. With reduced motion it only calls `swap`.
 * `signal` cancels it: the line goes to its place at once and `swap` is never called.
 */
export async function wipe(from: Element | null, swap: () => void, signal?: AbortSignal) {
  if (line) await line.wipe(from, swap, signal);
  else if (!signal?.aborted) swap();
}
