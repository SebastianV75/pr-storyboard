import { Shortcut } from "@/components/demo/shortcut";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { pr } from "@/lib/sample";

interface Props {
  id: string;
  note: string;
  /** Once sent, the text stays and the button starts over. */
  sent: boolean;
  onNote?: (note: string) => void;
  onSend?: () => void;
  onReset?: () => void;
}

/** Where the visitor writes what the agent should change. It is already written. */
export function RequestForm({ id, note, sent, onNote, onSend, onReset }: Props) {
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        (sent ? onReset : onSend)?.();
      }}
    >
      <label htmlFor={id} className="type-note text-soft">
        What {pr.agent} should change
      </label>
      <Textarea
        id={id}
        className="mt-2"
        // Longer than this, the answer would not fit its terminal.
        maxLength={140}
        readOnly={sent}
        value={note}
        onInput={(e) => onNote?.(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (sent || e.key !== "Enter" || !(e.ctrlKey || e.metaKey) || !note.trim()) return;
          e.preventDefault();
          onSend?.();
        }}
      />
      {/* One button for both, so it keeps the focus. A double click or a key held down counts once. */}
      <Button
        type="submit"
        size="lg"
        variant={sent ? "outline" : "default"}
        // With large text the button takes a second line.
        className="mt-3 h-auto min-h-10 max-w-full flex-wrap py-2 whitespace-normal pointer-coarse:min-h-11 noscript:hidden"
        aria-keyshortcuts={sent ? undefined : "Control+Enter Meta+Enter"}
        disabled={!sent && !note.trim()}
        onClick={(e) => e.detail > 1 && e.preventDefault()}
        onKeyDown={(e) => e.repeat && e.preventDefault()}
      >
        {sent ? "Start over" : <>Request changes <Shortcut>Ctrl Enter</Shortcut></>}
      </Button>
    </form>
  );
}
