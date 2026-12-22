import { Check } from "lucide-preact";
import type { TargetedKeyboardEvent, TargetedMouseEvent } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Answer } from "@/components/demo/answer";
import { RequestForm } from "@/components/demo/request-form";
import { Shortcut } from "@/components/demo/shortcut";
import { Stage } from "@/components/demo/stage";
import { GLIDE, START, still, useSeam } from "@/components/demo/use-seam";
import { Button } from "@/components/ui/button";
import { parts, pr, type Revision, size } from "@/lib/sample";

/** Where the visitor is: looking, writing a request, waiting for the agent, or done. */
type Step = "review" | "compose" | "sent" | "approved";

/** How long the sample agent takes to come back, in milliseconds. */
const WORK = 1800;
/** A click this soon after new buttons appear was meant for the old ones. */
const LATE = 500;

export function Demo() {
  const root = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const ask = useRef<HTMLButtonElement>(null);
  const answer = useRef<HTMLDivElement>(null);
  /** The shortcut that ran last, to tell when it is only being held. */
  const held = useRef("");
  /** When the second revision arrived. */
  const arrived = useRef(0);
  const seam = useSeam(root);
  const { dragging, split, glide } = seam;

  const [step, setStep] = useState<Step>("review");
  const [revision, setRevision] = useState<Revision>(1);
  /** The part that changed being pointed at. */
  const [part, setPart] = useState<number | null>(null);
  const [note, setNote] = useState<string>(pr.note);
  const [news, setNews] = useState("");
  const request = note.trim();

  // The agent comes back with a second revision, and the seam wipes over to show it.
  useEffect(() => {
    if (step !== "sent" || revision === 2) return;
    const wipe = setTimeout(() => dragging.current || still() || glide(100, GLIDE.wipe), WORK - GLIDE.wipe);
    const land = setTimeout(() => {
      // Undo is about to leave. If it has the focus, the shortcuts would stop working.
      if (answer.current?.contains(document.activeElement)) answer.current.focus({ preventScroll: true });
      arrived.current = performance.now();
      setRevision(2);
      setPart(null);
      setNews(`Revision 2 is here. ${pr.agent} removed the PDF export, and the file has 4 rows.`);
      if (!dragging.current) glide(START, GLIDE.back);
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

  return (
    <div
      ref={root}
      role="group"
      aria-label={`Try it: sample pull request ${pr.repo} ${pr.id}`}
      onKeyDown={onKeyDown}
    >
      {/* What was asked goes above the captures, like in the app. The seam passes between the columns. */}
      <div className="mt-10 mb-4 grid gap-y-3 md:mt-8 md:grid-cols-2">
        <p className="max-w-text text-pretty md:pr-half-gutter">
          <span className="text-soft">In this sample, you asked for:</span> {pr.ask}
        </p>
        <p className="text-pretty md:pl-half-gutter">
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
      <Stage seam={seam} revision={revision} part={part} stage={stage} frame={frame} />

      <div className="mt-8 grid grid-cols-1 gap-x-gutter gap-y-8 md:mt-10 md:grid-cols-2">
        <div>
          <h2 className="type-title">{pr.title}</h2>
          <p className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 type-note text-soft">
            <span className="type-data">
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
            {parts[revision].length} parts changed <Shortcut>N</Shortcut>
          </Button>
        </div>

        <div className="min-w-0" onClickCapture={onClickCapture}>
          {step === "review" && (
            <div className="flex flex-wrap gap-2 noscript:hidden">
              <Button ref={ask} size="lg" onClick={() => setStep("compose")} aria-keyshortcuts="r">
                Request changes <Shortcut>R</Shortcut>
              </Button>
              <Button size="lg" variant="outline" onClick={approve} aria-keyshortcuts="a">
                Approve <Shortcut>A</Shortcut>
              </Button>
            </div>
          )}

          {step === "compose" && (
            <RequestForm note={note} box={box} onNote={setNote} onSend={send} onCancel={() => setStep("review")} />
          )}

          {(step === "sent" || step === "approved") && (
            <Answer
              step={step}
              revision={revision}
              request={request}
              inner={answer}
              onApprove={approve}
              onUndo={undo}
              onRestart={restart}
            />
          )}
        </div>
      </div>
      <p className="sr-only" role="status">
        {news}
      </p>
    </div>
  );
}
