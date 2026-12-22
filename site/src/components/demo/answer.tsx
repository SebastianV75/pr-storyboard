import type { RefObject } from "preact";
import { Shortcut } from "@/components/demo/shortcut";
import { Button } from "@/components/ui/button";
import { added, pr, replyText, type Revision } from "@/lib/sample";
import { cn } from "cn";

interface Props {
  step: "sent" | "approved";
  revision: Revision;
  /** What the visitor asked for. */
  request: string;
  inner?: RefObject<HTMLDivElement | null>;
  onApprove?: () => void;
  onUndo?: () => void;
  onRestart?: () => void;
}

/** The answer as the agent reads it, and what can be done next. */
export function Answer({ step, revision, request, inner, onApprove, onUndo, onRestart }: Props) {
  const landed = step === "sent" && revision === 2;
  return (
    <div ref={inner} tabIndex={-1} className="outline-none" role="group" aria-label="What the agent reads">
      <p className="type-note text-soft">What {pr.agent} runs, and what it reads</p>
      <div className="mt-2 rounded-block bg-raised px-4 py-3 type-code break-words">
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
      <p className="mt-4 min-h-12 max-w-text text-pretty">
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
          <Button size="lg" onClick={onApprove} aria-keyshortcuts="a">
            Approve <Shortcut>A</Shortcut>
          </Button>
        )}
        {revision === 1 && (
          <Button size="lg" variant="outline" onClick={onUndo} aria-keyshortcuts="z">
            Undo <Shortcut>Z</Shortcut>
          </Button>
        )}
        {revision === 2 && (
          <Button size="lg" variant={landed ? "ghost" : "outline"} onClick={onRestart}>
            Start over
          </Button>
        )}
      </div>
    </div>
  );
}
