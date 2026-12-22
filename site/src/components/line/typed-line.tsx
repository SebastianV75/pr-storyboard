import { cn } from "cn";

interface Props {
  /** The whole command. It never wraps. */
  text: string;
  /** How long it takes, in milliseconds. */
  time: number;
  /** Without it, it is typed once when it arrives. With it, an island decides: `false` hides it. */
  play?: boolean;
  className?: string;
}

/** A command that is whole in the page and is uncovered letter by letter. `finish()` in lib/arrive.ts ends it. */
export function TypedLine({ text, time, play, className }: Props) {
  return (
    <span
      data-piece="typed"
      data-arrive={play === undefined ? "" : undefined}
      data-motion={play === undefined ? undefined : play ? "playing" : "waiting"}
      className={cn("inline-block type-code whitespace-pre", className)}
      style={{ "--typing": `${time}ms`, "--characters": String(text.length) }}
    >
      {text}
    </span>
  );
}
