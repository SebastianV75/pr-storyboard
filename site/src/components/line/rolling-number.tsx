import { cn } from "cn";

interface Props {
  /** Whole numbers, from 0 up. */
  from: number;
  to: number;
  /**
   * Without it, the number rolls once when it arrives, and stands at `to` until a script says so. With
   * it, an island decides: `false` stands at `from` and `true` rolls to `to`.
   */
  play?: boolean;
  /** Columns the value doesn't use take no room, for a number inside a sentence. */
  fit?: boolean;
  className?: string;
}

const format = (n: number) => n.toLocaleString("en-US");
/** The empty row of the column, under the 9. */
const EMPTY = "10";

/**
 * A number that rolls from one value to another, digit by digit. It is as wide as the longest of the
 * two, and aligned to the right. It is read aloud as one text, the value it stands for.
 */
export function RollingNumber({ from, to, play, fit, className }: Props) {
  const longest = Math.max(format(from).length, format(to).length);
  const [start, end] = [from, to].map((n) => format(n).padStart(longest));
  return (
    <span
      data-piece="number"
      data-fit={fit ? "" : undefined}
      data-arrive={play === undefined ? "" : undefined}
      data-motion={play === undefined ? undefined : play ? "playing" : "waiting"}
      className={cn("inline-flex whitespace-nowrap tabular-nums", className)}
    >
      <span className="sr-only">{format(play === false ? from : to)}</span>
      <span aria-hidden="true" className="flex shrink-0 overflow-y-clip">
        {[...end].map((last, i) => {
          const first = start[i];
          const shown = (c: string) => (c === " " ? "0" : "1");
          const place = longest - i;
          const digit = /\d/.test(first + last);
          return (
            <span
              key={place}
              data-digit
              className={cn("relative", digit && "[&>:last-child]:digits")}
              style={{
                "--place": String(place),
                "--from-shown": shown(first),
                "--to-shown": shown(last),
                "--from": first === " " ? EMPTY : first,
                "--to": last === " " ? EMPTY : last,
              }}
            >
              {digit ? (
                <>
                  <span className="invisible">0</span>
                  <span className="absolute top-0 left-0" />
                </>
              ) : (
                last.trim() || first
              )}
            </span>
          );
        })}
      </span>
    </span>
  );
}
