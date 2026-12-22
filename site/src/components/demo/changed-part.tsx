import { type parts, size } from "@/lib/sample";
import { cn } from "cn";

type Rect = (typeof parts)[1][number];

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
