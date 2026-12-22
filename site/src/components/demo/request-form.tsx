import type { RefObject } from "preact";
import { Shortcut } from "@/components/demo/shortcut";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { pr } from "@/lib/sample";

interface Props {
  note: string;
  box?: RefObject<HTMLTextAreaElement | null>;
  onNote?: (note: string) => void;
  onSend?: () => void;
  onCancel?: () => void;
}

/** Where the visitor writes what the agent should change. */
export function RequestForm({ note, box, onNote, onSend, onCancel }: Props) {
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        onSend?.();
      }}
    >
      <label htmlFor="request" className="type-note text-soft">
        What {pr.agent} should change. We wrote one for you, edit it if you like.
      </label>
      <Textarea
        ref={box}
        id="request"
        rows={3}
        className="mt-2"
        value={note}
        onInput={(e) => onNote?.(e.currentTarget.value)}
      />
      <div className="mt-3 flex flex-wrap gap-2">
        <Button type="submit" size="lg" disabled={!note.trim()}>
          Send <Shortcut>Ctrl Enter</Shortcut>
        </Button>
        <Button type="button" size="lg" variant="ghost" onClick={onCancel}>
          Cancel <Shortcut>Esc</Shortcut>
        </Button>
      </div>
    </form>
  );
}
