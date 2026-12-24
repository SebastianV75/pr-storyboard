import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Capture } from "@/components/demo/capture";
import { RequestForm } from "@/components/demo/request-form";
import { RollingNumber } from "@/components/line/rolling-number";
import { Stage } from "@/components/line/stage";
import { TypedLine } from "@/components/line/typed-line";
import { arrive, finish } from "@/lib/arrive";
import { wipe } from "@/lib/line";
import { added, pr, replyText } from "@/lib/sample";
import { cn } from "cn";

/** How long the agent's first command takes to type, and when its second one does, in milliseconds. */
const REPLY = 600;
const ADD = { at: 1300, time: 500 };

/** What the visitor has seen happen. "landed" is the second revision, and how the page is written. */
const STEPS = ["waiting", "sent", "adding", "added", "landed"] as const;
type Step = (typeof STEPS)[number];

/**
 * The third section of docs/LANDING.md: the request on the left, what the agent reads on the right,
 * and the second revision that comes back. In the page as written it has already come back, so without
 * scripts nothing is missing. A script takes it to its start while nobody is looking.
 */
export function Answer() {
  const root = useRef<HTMLDivElement>(null);
  const terminal = useRef<HTMLDivElement>(null);
  /** What is on its way, to cancel it. */
  const running = useRef<{ timers: number[]; wipe: AbortController }>(null);

  const [step, setStep] = useState<Step>("landed");
  /** The first command. */
  const [reply, setReply] = useState<"waiting" | "typing" | "done">("done");
  /** Goes up when something jumps to its end, so it is drawn there instead of moving there. */
  const [jumps, setJumps] = useState(0);
  const [note, setNote] = useState<string>(pr.note);
  const [news, setNews] = useState("");

  const reached = (at: Step) => STEPS.indexOf(step) >= STEPS.indexOf(at);
  const landed = step === "landed";

  function cancel() {
    const run = running.current;
    running.current = null;
    run?.timers.forEach(clearTimeout);
    run?.wipe.abort();
  }

  function land() {
    setStep("landed");
    setNews("Revision 2. 4 rows, 1 kB.");
  }

  /** The visitor took the line, or nobody is looking: whatever is on its way is there. */
  function jump() {
    if (!running.current) return;
    cancel();
    setJumps((n) => n + 1);
    land();
  }

  /**
   * On a narrow screen the request is above the stage, so what answers it could play behind the line or
   * under the fold. This brings the stage up to where its line is at rest, keeping the button in view
   * when there is room for both.
   */
  function show() {
    // As `WIDE` in lib/line.ts.
    if (matchMedia("(width > 900px)").matches) return;
    const { top, height } = root.current!.querySelector("[data-stage]")!.getBoundingClientRect();
    const by = top - Math.max(24, Math.min(0.3 * innerHeight, innerHeight - height));
    const instant = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (by > 0) scrollBy({ top: by, behavior: instant ? "instant" : "smooth" });
  }

  function send() {
    cancel();
    show();
    // Sending finishes the first command at once, and it doesn't arrive after that.
    finish(terminal.current!);
    setJumps((n) => n + 1);
    setStep("sent");
    const run = { timers: [] as number[], wipe: new AbortController() };
    running.current = run;
    run.timers.push(
      window.setTimeout(() => setStep("adding"), ADD.at),
      window.setTimeout(async () => {
        setStep("added");
        // The second revision is drawn while the line covers its side.
        await wipe(root.current, land, run.wipe.signal);
        if (running.current === run) running.current = null;
      }, ADD.at + ADD.time),
    );
  }

  function reset() {
    cancel();
    setJumps((n) => n + 1);
    setStep("waiting");
    setNote(pr.note);
    setNews("");
  }

  useLayoutEffect(() => {
    const { top, bottom } = root.current!.getBoundingClientRect();
    // With somebody looking at it, it stays as it is.
    if (top < innerHeight && bottom > 0) return;
    setStep("waiting");
  }, []);

  useEffect(() => {
    let typing = 0;
    const forget = arrive(terminal.current!, {
      wait: () => setReply("waiting"),
      play: () => {
        setReply("typing");
        typing = window.setTimeout(() => setReply("done"), REPLY);
      },
      finish: () => {
        clearTimeout(typing);
        setJumps((n) => n + 1);
        setReply("done");
      },
    });
    return () => {
      clearTimeout(typing);
      forget();
    };
  }, []);

  useEffect(() => {
    const box = root.current!;
    const out = new IntersectionObserver(([{ isIntersecting }]) => isIntersecting || jump());
    out.observe(box);
    const reduced = matchMedia("(prefers-reduced-motion: reduce)");
    const less = () => reduced.matches && jump();
    reduced.addEventListener("change", less);
    // lib/line.ts says so when the visitor moves the line over this stage.
    box.addEventListener("line-taken", jump);
    return () => {
      out.disconnect();
      reduced.removeEventListener("change", less);
      box.removeEventListener("line-taken", jump);
      cancel();
    };
  }, []);

  const sent = step !== "waiting";
  const form = (id: string) => <RequestForm id={id} note={note} sent={sent} onNote={setNote} onSend={send} onReset={reset} />;
  // Both sides draw the file narrow, so the two cards are alike at any width.
  const file = (after: 1 | 2, rolls?: boolean) => (
    <div className="h-full max-w-xl">
      <Capture
        sample="file"
        after={after}
        rows={rolls && <RollingNumber key={jumps} from={1284} to={4} play={landed} fit />}
        kb={rolls && <RollingNumber key={jumps} from={212} to={1} play={landed} fit />}
      />
    </div>
  );

  return (
    <div ref={root}>
      {/* On a narrow screen the request goes above the terminal, out of the stage. */}
      <div className="px-page pb-6 wide:hidden">{form("request-narrow")}</div>
      <Stage
        name="what the agent reads, and the file of the second revision"
        labels={["Revision 1", landed ? "Revision 2" : "Waiting for revision 2"]}
        // Next to the line of a narrow screen there is no room for the first label.
        className="grid min-h-128 grid-cols-1 wide:min-h-120 [&>div:nth-child(-n+2)]:static [&>div:nth-child(-n+2)]:[grid-area:1/1] [&_[data-line-move]>span:first-child]:hidden wide:[&_[data-line-move]>span:first-child]:flex"
        before={
          <div className="flex h-full flex-col wide:w-(--rest)">
            <div className="min-h-0 flex-1 pt-14 pr-half-gutter pl-page">
              <div className="hidden wide:block">{form("request")}</div>
            </div>
            <div className="h-36 shrink-0 bg-capture pl-(--rest-narrow) wide:pl-0">{file(1)}</div>
          </div>
        }
        after={
          <div className="flex h-full flex-col bg-panel">
            <div
              ref={terminal}
              role="group"
              aria-label={`What ${pr.agent} reads`}
              className="flex-1 pt-14 pr-page pl-[calc(var(--rest-narrow)+min(--spacing(8),10%))] type-code break-words wide:pl-[calc(var(--rest)+var(--spacing-half-gutter))]"
            >
              <p className="text-soft">
                {/* With large text on a narrow screen it takes a second line instead of being cut. */}
                <TypedLine key={jumps} className="whitespace-pre-wrap" text="twoup reply … --wait 600" time={REPLY} play={reply !== "waiting"} />
              </p>
              <p className={cn(reply !== "done" && "invisible")}>waiting</p>
              {/* The room is there from the start, so nothing jumps when it prints. */}
              <p className={cn("whitespace-pre-wrap", !sent && "invisible")}>{replyText(note.trim() || pr.note)}</p>
              <p className="mt-3 text-soft">
                <TypedLine key={jumps} text="twoup add …" time={ADD.time} play={reached("adding")} />
              </p>
              <p className={cn(!reached("added") && "invisible")}>{added(2)}</p>
            </div>
            <div className="ml-(--rest-narrow) h-36 shrink-0 bg-capture wide:ml-(--rest)">{file(landed ? 2 : 1, true)}</div>
          </div>
        }
      />
      <p className="sr-only" role="status">
        {news}
      </p>
    </div>
  );
}
