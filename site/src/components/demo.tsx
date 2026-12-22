import { Check, ChevronsLeftRight } from "lucide-preact";
import type { ComponentChildren, Ref, TargetedKeyboardEvent, TargetedMouseEvent, TargetedPointerEvent } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Capture } from "@/components/capture";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { Textarea } from "@/components/ui/textarea";
import { added, parts, pr, replyText, type Revision, size } from "@/lib/sample";
import { cn } from "cn";

/** Where the visitor is: looking, writing a request, waiting for the agent, or done. */
type Step = "review" | "compose" | "sent" | "approved";

/** How long the sample agent takes to come back, and to uncover what it did. */
const WORK = 1800;
const WIPE = 320;
/** A click this soon after new buttons appear was meant for the old ones. */
const LATE = 500;

const START = 50;

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

const Key = ({ children }: { children: ComponentChildren }) => (
  <Kbd
    className="bg-transparent px-0 font-mono text-[13px] text-current opacity-75 pointer-coarse:hidden"
    aria-hidden="true"
  >
    {children}
  </Kbd>
);

export function Demo() {
  const root = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const range = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const ask = useRef<HTMLButtonElement>(null);
  const answer = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  const split = useRef(START);
  /** The shortcut that ran last, to tell when it is only being held. */
  const held = useRef("");
  const moving = useRef(0);
  /** When the second revision arrived. */
  const arrived = useRef(0);
  /** Where a finger landed, until it moves sideways. */
  const touch = useRef<[number, number] | null>(null);

  const [step, setStep] = useState<Step>("review");
  const [revision, setRevision] = useState<Revision>(1);
  /** The part that changed being pointed at. */
  const [part, setPart] = useState<number | null>(null);
  const [note, setNote] = useState<string>(pr.note);
  const [news, setNews] = useState("");
  const request = note.trim();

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

  function glide(to: number, time = 280) {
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

  // The agent comes back with a second revision, and the seam wipes over to show it.
  useEffect(() => {
    if (step !== "sent" || revision === 2) return;
    const wipe = setTimeout(() => dragging.current || still() || glide(100, WIPE), WORK - WIPE);
    const land = setTimeout(() => {
      // Undo is about to leave. If it has the focus, the shortcuts would stop working.
      if (answer.current?.contains(document.activeElement)) answer.current.focus({ preventScroll: true });
      arrived.current = performance.now();
      setRevision(2);
      setPart(null);
      setNews(`Revision 2 is here. ${pr.agent} removed the PDF export, and the file has 4 rows.`);
      if (!dragging.current) glide(START, 700);
    }, WORK);
    return () => {
      clearTimeout(wipe);
      clearTimeout(land);
    };
  }, [step, revision]);

  // Focus goes where the next key makes sense. Not when the page opens.
  const opened = useRef(false);
  useLayoutEffect(() => {
    if (opened.current) {
      ({ review: ask, compose: box, sent: answer, approved: answer })[step].current?.focus();
      if (step === "compose") box.current?.setSelectionRange(note.length, note.length);
    }
    opened.current = true;
  }, [step]);

  function point() {
    const n = part === null ? 0 : (part + 1) % parts[revision].length;
    setPart(n);
    // Uncover the part if the seam is over it.
    const s = stage.current!.getBoundingClientRect();
    const f = frame.current!.getBoundingClientRect();
    const left = f.left - s.left + (parts[revision][n][0] / size.w) * f.width;
    const clear = ((left - 24) / s.width) * 100;
    if (split.current > clear) glide(Math.max(0, clear));
  }

  function flip() {
    glide(split.current > 50 ? 0 : 100);
  }

  function send() {
    if (!request) return;
    setStep("sent");
    setNews(`Request sent. ${pr.agent} is making the changes.`);
  }

  function approve() {
    setStep("approved");
    setNews(`Approved. ${pr.agent} can read your answer.`);
  }

  function undo() {
    setNews("Undone. The pull request needs your decision again.");
    setStep("review");
  }

  function restart() {
    setNews("Back to the first revision.");
    setRevision(1);
    setPart(null);
    setNote(pr.note);
    setStep("review");
    glide(START);
  }

  const landed = step === "sent" && revision === 2;
  const canUndo = (step === "sent" || step === "approved") && revision === 1;

  function onKeyDown(e: TargetedKeyboardEvent<HTMLDivElement>) {
    if (e.isComposing) return;
    // A key held down counts once: the `r` that opens the request must not end up written in it.
    if (e.repeat && held.current === e.key) return e.preventDefault();
    // The same for the Enter that presses a button and leaves the focus in the text.
    held.current = e.key === "Enter" && e.target !== box.current ? "Enter" : "";
    if (step === "compose") {
      if (e.key === "Escape") setStep("review");
      else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) send();
      else return;
      e.preventDefault();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key === "b") flip();
    else if (key === "n") point();
    else if (key === "r" && step === "review") setStep("compose");
    else if (key === "a" && (step === "review" || landed)) approve();
    else if (key === "z" && canUndo) undo();
    else return;
    held.current = e.key;
    e.preventDefault();
  }

  /** Buttons take each other's place, so a double click or a late one could decide by accident. */
  function onClickCapture(e: TargetedMouseEvent<HTMLDivElement>) {
    const late = landed && e.detail > 0 && performance.now() - arrived.current < LATE;
    if (!late && e.detail < 2) return;
    e.preventDefault();
    e.stopPropagation();
  }

  function drag(e: TargetedPointerEvent<HTMLDivElement>) {
    const box = stage.current!.getBoundingClientRect();
    put(((e.clientX - box.left) / box.width) * 100);
  }

  return (
    <div
      ref={root}
      role="group"
      aria-label={`Try it: sample pull request ${pr.repo} ${pr.id}`}
      onKeyDown={onKeyDown}
    >
      {/* What was asked goes above the captures, like in the app. The seam passes between the columns. */}
      <div className="mt-10 mb-4 grid gap-y-3 md:mt-8 md:grid-cols-2">
        <p className="max-w-[52ch] text-pretty md:pr-8">
          <span className="text-soft">In this sample, you asked for:</span> {pr.ask}
        </p>
        <p className="text-pretty md:pl-8">
          {revision === 1 ? (
            <>
              The checks pass, but two things are wrong.
              <span className="noscript:hidden"> Drag the line to find them.</span>
              {/* A phone shows the right side of the captures, without the filters. */}
              <span className="sm:hidden"> The filters leave 4 invoices.</span>
            </>
          ) : (
            "Revision 2. Both problems are gone."
          )}
        </p>
      </div>
      <div
        ref={stage}
        data-stage
        className="relative h-101 cursor-ew-resize touch-pan-y overflow-clip select-none rounded-xl bg-white sm:aspect-[880/420] sm:h-auto"
        onPointerDown={(e) => {
          if (e.button !== 0 || (e.target as Element).closest("button")) return;
          settle();
          dragging.current = true;
          // So the shortcuts work after dragging too.
          range.current?.focus({ preventScroll: true });
          e.currentTarget.setPointerCapture(e.pointerId);
          // On touch, wait for a sideways move: the first contact may be the start of a scroll.
          touch.current = e.pointerType === "touch" ? [e.clientX, e.clientY] : null;
          if (!touch.current) drag(e);
        }}
        onLostPointerCapture={() => {
          dragging.current = false;
        }}
        onMouseDown={(e) => (e.target as Element).closest("button") || e.preventDefault()}
        onPointerMove={(e) => {
          if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
          if (touch.current) {
            const [dx, dy] = [e.clientX - touch.current[0], e.clientY - touch.current[1]].map(Math.abs);
            if (dx < 6 || dx < dy) return;
            touch.current = null;
          }
          drag(e);
        }}
      >
        <Side>
          <Capture />
        </Side>
        <div className="absolute inset-0 [clip-path:inset(0_0_0_var(--split))]">
          <Side inner={frame}>
            <Capture after={revision} />
            {parts[revision].map((rect, i) => (
              <Outline key={rect.join()} rect={rect} on={part === i} />
            ))}
          </Side>
        </div>

        <input
          ref={range}
          type="range"
          min={0}
          max={100}
          defaultValue={START}
          aria-label="Divider between before and after"
          aria-valuetext={told(START)}
          className="peer sr-only"
          onInput={(e) => {
            settle();
            put(Number(e.currentTarget.value));
          }}
          onKeyDown={(e) => {
            const by = { ArrowLeft: -4, ArrowDown: -4, ArrowRight: 4, ArrowUp: 4 }[e.key];
            if (!by) return;
            e.preventDefault();
            settle();
            put(split.current + by);
          }}
        />
        <div
          className="pointer-events-none absolute inset-y-0 left-(--split) w-[3px] -translate-x-1/2 bg-seam forced-color-adjust-none peer-focus-visible:[&>span]:ring-[3px]"
          aria-hidden="true"
        >
          <span className="absolute top-1/2 left-1/2 grid size-10 -translate-1/2 place-items-center rounded-full bg-seam text-[#171817] ring-blue-700 ring-offset-2 ring-offset-white">
            <ChevronsLeftRight className="size-5" strokeWidth={1.75} />
          </span>
        </div>
        <Tag side="before" onClick={() => glide(100)} />
        <Tag side="after" onClick={() => glide(0)} />
      </div>

      <div className="mt-8 grid grid-cols-1 gap-x-16 gap-y-8 md:mt-10 md:grid-cols-2">
        <div>
          <h2 className="text-xl font-semibold tracking-[-0.015em]">{pr.title}</h2>
          <p className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-soft">
            <span className="font-mono text-[13px]">
              {pr.repo} #{pr.id}
            </span>
            <span>{pr.agent}</span>
            <span>Revision {revision}</span>
            <span className="inline-flex items-center gap-1.5">
              <Check className="size-3.5 text-good" strokeWidth={2} aria-hidden="true" />
              Checks pass
            </span>
          </p>
          <Button
            variant="ghost"
            className="mt-2 -ml-3 px-3 noscript:hidden"
            onClick={point}
            aria-keyshortcuts="n"
          >
            {parts[revision].length} parts changed <Key>N</Key>
          </Button>
        </div>

        <div className="min-w-0" onClickCapture={onClickCapture}>
          {step === "review" && (
            <div className="flex flex-wrap gap-2 noscript:hidden">
              <Button ref={ask} size="lg" onClick={() => setStep("compose")} aria-keyshortcuts="r">
                Request changes <Key>R</Key>
              </Button>
              <Button size="lg" variant="outline" onClick={approve} aria-keyshortcuts="a">
                Approve <Key>A</Key>
              </Button>
            </div>
          )}

          {step === "compose" && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                send();
              }}
            >
              <label htmlFor="request" className="text-sm text-soft">
                What {pr.agent} should change. We wrote one for you, edit it if you like.
              </label>
              <Textarea
                ref={box}
                id="request"
                rows={3}
                className="mt-2"
                value={note}
                onInput={(e) => setNote(e.currentTarget.value)}
              />
              <div className="mt-3 flex flex-wrap gap-2">
                <Button type="submit" size="lg" disabled={!request}>
                  Send <Key>Ctrl Enter</Key>
                </Button>
                <Button type="button" size="lg" variant="ghost" onClick={() => setStep("review")}>
                  Cancel <Key>Esc</Key>
                </Button>
              </div>
            </form>
          )}

          {(step === "sent" || step === "approved") && (
            <div ref={answer} tabIndex={-1} className="outline-none" role="group" aria-label="What the agent reads">
              <p className="text-sm text-soft">What {pr.agent} runs, and what it reads</p>
              <div className="mt-2 rounded-lg bg-raised px-4 py-3 font-mono text-[13px]/6 break-words">
                <p className="text-soft">
                  twoup reply --repo {pr.repo} --pr {pr.id} <span className="whitespace-nowrap">--wait 600</span>
                </p>
                <p className="whitespace-pre-wrap">{replyText(step === "approved" ? null : request)}</p>
                {step === "sent" && (
                  // It keeps its room while the agent works, so nothing jumps when it comes back.
                  <div className={cn("mt-3", !landed && "invisible")}>
                    <p className="text-soft">
                      twoup add --repo {pr.repo} --pr {pr.id} …
                    </p>
                    <p>{added(2)}</p>
                  </div>
                )}
              </div>
              <p className="mt-4 min-h-12 max-w-[52ch] text-pretty">
                {step === "approved"
                  ? revision === 1
                    ? "Approved, with both problems still in it. Undo and look again?"
                    : "Approved. Your agent knows, and merging on GitHub is still up to you."
                  : landed
                    ? "The PDF button is gone and the file has 4 rows. In this sample, the second revision is always the same."
                    : `${pr.agent} is making the changes…`}
              </p>
              <div className="mt-3 flex flex-wrap gap-2">
                {landed && (
                  <Button size="lg" onClick={approve} aria-keyshortcuts="a">
                    Approve <Key>A</Key>
                  </Button>
                )}
                {canUndo && (
                  <Button size="lg" variant="outline" onClick={undo} aria-keyshortcuts="z">
                    Undo <Key>Z</Key>
                  </Button>
                )}
                {revision === 2 && (
                  <Button size="lg" variant={landed ? "ghost" : "outline"} onClick={restart}>
                    Start over
                  </Button>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
      <p className="sr-only" role="status">
        {news}
      </p>
    </div>
  );
}

function told(v: number) {
  const n = Math.round(v);
  return n === 0 ? "All after" : n === 100 ? "All before" : `${n}% before, ${100 - n}% after`;
}

/** A capture that fills the stage. On narrow screens it keeps a readable size and shows its right side. */
function Side({ inner, children }: { inner?: Ref<HTMLDivElement>; children: ComponentChildren }) {
  return (
    <div ref={inner} className="absolute top-0 right-0 aspect-[880/420] h-90 sm:h-full">
      {children}
    </div>
  );
}

/** What the app draws around a part that changed. The capture is always light, so the color is too. */
function Outline({ rect: [x, y, w, h], on }: { rect: readonly [number, number, number, number]; on: boolean }) {
  return (
    <div
      data-outline
      aria-hidden="true"
      className={cn(
        "absolute -m-1 box-content rounded-lg border-2 border-[#2864d8] p-0.5 transition-colors",
        on && "bg-[#2864d8]/12",
      )}
      style={{
        left: `${(x / size.w) * 100}%`,
        top: `${(y / size.h) * 100}%`,
        width: `${(w / size.w) * 100}%`,
        height: `${(h / size.h) * 100}%`,
      }}
    />
  );
}

function Tag({ side, onClick }: { side: "before" | "after"; onClick: () => void }) {
  const before = side === "before";
  return (
    // Held to the seam, and cut by the stage when there is no room left on that side. With the
    // keyboard on it, it comes back into view.
    <button
      type="button"
      onClick={onClick}
      aria-label={before ? "Show all of before" : "Show all of after"}
      className={cn(
        "noscript:hidden absolute bottom-3 left-(--split) flex h-7 cursor-pointer items-center rounded-md bg-[#2c2c2a] px-2.5 text-xs font-medium text-white outline-none hover:bg-[#171817] focus-visible:z-10 focus-visible:ring-3 focus-visible:ring-blue-700",
        before
          ? "-translate-x-[calc(100%+12px)] focus-visible:left-[max(var(--split),84px)]"
          : "translate-x-3 focus-visible:left-[min(var(--split),calc(100%-76px))]",
      )}
    >
      {before ? "Before" : "After"}
    </button>
  );
}
