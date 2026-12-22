import { Check, ChevronsLeftRight } from "lucide-preact";
import type { ComponentChildren, Ref, TargetedKeyboardEvent, TargetedPointerEvent } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Capture } from "@/components/capture";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Kbd } from "@/components/ui/kbd";
import { Textarea } from "@/components/ui/textarea";
import { pr, replyText, size } from "@/lib/sample";
import { cn } from "cn";

type Step = "review" | "compose" | "changes" | "approved";

const START = 50;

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
  const note = useRef<HTMLTextAreaElement>(null);
  const ask = useRef<HTMLButtonElement>(null);
  const answer = useRef<HTMLDivElement>(null);
  const split = useRef(START);
  /** The shortcut that ran last, to tell when it is only being held. */
  const held = useRef("");
  const moving = useRef(0);
  /** Where a finger landed, until it moves sideways. */
  const touch = useRef<[number, number] | null>(null);

  const [step, setStep] = useState<Step>("review");
  const [finding, setFinding] = useState(0);
  const [include, setInclude] = useState<boolean[]>(pr.findings.map(() => true));
  const [said, setSaid] = useState("");
  const [news, setNews] = useState("");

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

  function glide(to: number) {
    settle();
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return put(to);
    const from = split.current;
    const start = performance.now();
    const tick = (now: number) => {
      const p = Math.min(1, (now - start) / 280);
      put(from + (to - from) * (1 - (1 - p) ** 3));
      if (p < 1) moving.current = requestAnimationFrame(tick);
    };
    moving.current = requestAnimationFrame(tick);
  }

  useEffect(() => () => cancelAnimationFrame(moving.current), []);

  // Focus goes where the next key makes sense. Not when the page opens.
  const opened = useRef(false);
  useLayoutEffect(() => {
    if (opened.current)
      ({ review: ask, compose: note, changes: answer, approved: answer })[step].current?.focus();
    opened.current = true;
  }, [step]);

  function point(n: number) {
    setFinding(n);
    // Uncover the finding if the seam is over it.
    const s = stage.current!.getBoundingClientRect();
    const f = frame.current!.getBoundingClientRect();
    const left = f.left - s.left + (pr.findings[n].rect[0] / size.w) * f.width;
    const clear = ((left - 24) / s.width) * 100;
    if (split.current > clear) glide(Math.max(0, clear));
  }

  function flip() {
    glide(split.current > 50 ? 0 : 100);
  }

  function compose() {
    setStep("compose");
  }

  function review() {
    setStep("review");
  }

  function decide(to: "changes" | "approved") {
    setStep(to);
    setNews(
      to === "approved" ? `Approved. ${pr.agent} can read your answer.` : `Request ready for ${pr.agent}.`,
    );
  }

  function undo() {
    setNews("Undone. The pull request needs your decision again.");
    review();
  }

  const requests = [
    ...pr.findings.filter((_, i) => include[i]).map((f) => f.request as string),
    ...(said.trim() ? [said.trim()] : []),
  ];

  function onKeyDown(e: TargetedKeyboardEvent<HTMLDivElement>) {
    if (e.isComposing) return;
    // A key held down counts once: the `r` that opens the request must not end up written in it.
    if (e.repeat && held.current === e.key) return e.preventDefault();
    held.current = "";
    if (step === "compose") {
      if (e.key === "Escape") review();
      else if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && requests.length) decide("changes");
      else return;
      e.preventDefault();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const open = step === "review";
    const key = e.key.toLowerCase();
    if (key === "b") flip();
    else if (key === "n") point((finding + 1) % pr.findings.length);
    else if (key === "r" && open) compose();
    else if (key === "a" && open) decide("approved");
    else if (key === "z" && !open) undo();
    else return;
    held.current = e.key;
    e.preventDefault();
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
      <div
        ref={stage}
        data-stage
        className="relative h-101 cursor-ew-resize touch-pan-y overflow-clip select-none rounded-xl bg-white sm:aspect-[880/420] sm:h-auto"
        onPointerDown={(e) => {
          if (e.button !== 0 || (e.target as Element).closest("button")) return;
          settle();
          // So the shortcuts work after dragging too.
          range.current?.focus({ preventScroll: true });
          e.currentTarget.setPointerCapture(e.pointerId);
          // On touch, wait for a sideways move: the first contact may be the start of a scroll.
          touch.current = e.pointerType === "touch" ? [e.clientX, e.clientY] : null;
          if (!touch.current) drag(e);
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
          <Capture after={false} />
        </Side>
        <div className="absolute inset-0 [clip-path:inset(0_0_0_var(--split))]">
          <Side inner={frame}>
            <Capture after />
            {pr.findings.map((f, i) => (
              <Mark key={f.title} n={i} on={finding === i} />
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
          <p className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-sm text-soft">
            <span>{pr.agent}</span>
            <span className="tabular-nums">{pr.lines}</span>
            {pr.checks.map((c) => (
              <span key={c} className="inline-flex items-center gap-1.5">
                <Check className="size-3.5 text-good" strokeWidth={2} aria-hidden="true" />
                {c}
              </span>
            ))}
          </p>
          <p className="mt-6 text-sm text-soft">What you asked for</p>
          <p className="mt-1 max-w-[52ch] text-pretty text-soft">
            {pr.ask.map((a) =>
              a.met ? (
                a.text
              ) : (
                <span
                  key={a.text}
                  className="text-foreground underline decoration-bad decoration-2 underline-offset-4"
                >
                  {a.text}
                  <span className="sr-only"> (not met)</span>
                </span>
              ),
            )}
          </p>
        </div>

        <div className="min-w-0">
          <ul className="-ml-3 grid gap-1 max-md:-mr-3">
            {pr.findings.map((f, i) => (
              <li key={f.title}>
                <button
                  type="button"
                  aria-pressed={finding === i}
                  onClick={() => point(i)}
                  className={cn(
                    "flex w-full items-start gap-3 rounded-lg px-3 py-2.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring",
                    finding === i ? "bg-bad/12" : "hover:bg-raised",
                  )}
                >
                  <Pin n={i} on={finding === i} className="mt-0.5" />
                  <span className="min-w-0">
                    <span className="block text-pretty">{f.title}</span>
                    <span className="block font-mono text-xs/5 break-all text-soft">{f.place}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>

          <div className="mt-5">
            {step === "review" && (
              <div className="flex flex-wrap gap-2">
                <Button ref={ask} size="lg" onClick={compose} aria-keyshortcuts="r">
                  Request changes <Key>R</Key>
                </Button>
                <Button size="lg" variant="outline" onClick={() => decide("approved")} aria-keyshortcuts="a">
                  Approve <Key>A</Key>
                </Button>
              </div>
            )}

            {step === "compose" && (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (requests.length) decide("changes");
                }}
              >
                <fieldset className="grid gap-3">
                  <legend className="mb-3 text-sm text-soft">What {pr.agent} should change</legend>
                  {pr.findings.map((f, i) => (
                    <div key={f.title} className="flex items-start gap-3 text-sm">
                      <Checkbox
                        id={`include-${i}`}
                        className="mt-0.5"
                        checked={include[i]}
                        onChange={(e) => {
                          const on = e.currentTarget.checked;
                          setInclude(include.map((was, at) => (at === i ? on : was)));
                        }}
                      />
                      <label htmlFor={`include-${i}`} className="text-pretty">
                        {f.request}
                      </label>
                    </div>
                  ))}
                </fieldset>
                <Textarea
                  ref={note}
                  aria-label="Add your own words"
                  placeholder="Add anything else"
                  className="mt-4"
                  value={said}
                  onInput={(e) => setSaid(e.currentTarget.value)}
                />
                <div className="mt-3 flex flex-wrap justify-end gap-2">
                  <Button type="button" size="lg" variant="ghost" onClick={review}>
                    Cancel <Key>Esc</Key>
                  </Button>
                  <Button type="submit" size="lg" disabled={!requests.length}>
                    Send <Key>Ctrl Enter</Key>
                  </Button>
                </div>
              </form>
            )}

            {(step === "changes" || step === "approved") && (
              <div
                ref={answer}
                tabIndex={-1}
                className="rounded-lg outline-none"
                role="group"
                aria-label="What the agent reads"
              >
                <p className="text-sm text-soft">
                  {step === "approved" ? "Approved." : "Request ready."} {pr.agent} reads this:
                </p>
                <div className="mt-2 rounded-lg bg-raised px-4 py-3 font-mono text-[13px]/6">
                  <p className="break-words text-soft">
                    twoup reply --repo {pr.repo} --pr {pr.id}
                  </p>
                  <p className="mt-2 whitespace-pre-wrap break-words">
                    {replyText(step === "approved" ? null : requests)}
                  </p>
                </div>
                <div className="mt-3 flex items-center justify-between gap-4">
                  <p className="text-sm text-pretty text-soft">
                    {step === "approved" ? "Nothing is merged on GitHub." : "Nothing leaves this page."}
                  </p>
                  <Button size="lg" variant="outline" onClick={undo} aria-keyshortcuts="z">
                    Undo <Key>Z</Key>
                  </Button>
                </div>
              </div>
            )}
          </div>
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

function Pin({ n, on, className }: { n: number; on: boolean; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid size-5 shrink-0 place-items-center rounded-full text-xs font-medium tabular-nums inset-ring-[1.5px] inset-ring-bad",
        on ? "bg-bad text-on-bad" : "text-bad",
        className,
      )}
    >
      {n + 1}
    </span>
  );
}

/** A finding on the capture. The capture is always light, so its colors don't follow the theme. */
function Mark({ n, on }: { n: number; on: boolean }) {
  const { rect, label } = pr.findings[n];
  const [x, y, w, h] = rect;
  const below = y < 100;
  return (
    <div
      aria-hidden="true"
      className={cn(
        // High contrast modes drop the ring, so there it is an outline.
        "absolute rounded-lg inset-ring-[#c43129] transition-shadow forced-colors:-outline-offset-2",
        on ? "bg-[#c43129]/8 inset-ring-2 forced-colors:outline-3" : "inset-ring-1 forced-colors:outline-1",
      )}
      style={{
        left: `${(x / size.w) * 100}%`,
        top: `${(y / size.h) * 100}%`,
        width: `${(w / size.w) * 100}%`,
        height: `${(h / size.h) * 100}%`,
      }}
    >
      <span
        className={cn(
          "absolute right-0 flex items-center gap-1.5 rounded-full py-0.5 pr-1 pl-1 text-xs sm:pr-2.5 font-medium whitespace-nowrap inset-ring-1 inset-ring-[#c43129] lg:text-sm",
          below ? "top-full mt-1.5" : "bottom-full mb-1.5",
          on ? "bg-[#c43129] text-white" : "bg-white text-[#c43129]",
        )}
      >
        <span
          className={cn(
            "grid size-4 place-items-center rounded-full text-[11px] lg:size-5 lg:text-xs",
            on ? "bg-white text-[#c43129]" : "bg-[#c43129] text-white",
          )}
        >
          {n + 1}
        </span>
        <span className="max-sm:hidden">{label}</span>
      </span>
    </div>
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
        "absolute bottom-3 left-(--split) flex h-7 cursor-pointer items-center rounded-md bg-[#2c2c2a] px-2.5 text-xs font-medium text-white outline-none hover:bg-[#171817] focus-visible:z-10 focus-visible:ring-3 focus-visible:ring-blue-700",
        before
          ? "-translate-x-[calc(100%+12px)] focus-visible:left-[max(var(--split),84px)]"
          : "translate-x-3 focus-visible:left-[min(var(--split),calc(100%-76px))]",
      )}
    >
      {before ? "Before" : "After"}
    </button>
  );
}
