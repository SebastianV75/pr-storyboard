import { type Rect, size } from "@/lib/sample";
import { cn } from "cn";

/** What the app draws around a part that changed. */
export function ChangedPart({ rect: [x, y, w, h], on }: { rect: Rect; on?: boolean }) {
  return (
    <div
      data-outline
      aria-hidden="true"
      className={cn(
        "absolute -m-1 box-content rounded-block border-2 border-capture-mark p-0.5 transition-colors",
        on && "bg-capture-mark/12",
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

/** The same outline drawn inside a capture, in its units, so it stays on its part at any size. */
export function ChangedMark({ rect: [x, y, w, h], uncover }: { rect: Rect; uncover?: boolean }) {
  return (
    <rect
      data-outline
      data-mark={uncover ? "" : undefined}
      x={x - 3}
      y={y - 3}
      width={w + 6}
      height={h + 6}
      rx="8"
      fill="none"
      stroke-width="2"
      // Two pixels at any size, and it grows from its middle.
      vector-effect="non-scaling-stroke"
      className="origin-center stroke-capture-mark transform-fill"
    />
  );
}
