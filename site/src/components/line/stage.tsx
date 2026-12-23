import type { ComponentChildren } from "preact";
import { cn } from "cn";
import { Seam } from "@/components/twoup/seam";

interface Props {
  /** The two sides. They take the whole stage, one over the other. From Astro, they are slots. */
  before?: ComponentChildren;
  after?: ComponentChildren;
  /** What each side is called, next to the line. */
  labels?: [before: string, after: string];
  /** What is compared, for who can't see it. */
  name: string;
  /** Its height, such as `h-120`. */
  className?: string;
}

/**
 * Two layers of the same size, and the line that says where one ends. It is static: lib/line.ts moves
 * it, so it needs no `client:*`, and it also works inside an island.
 */
export function Stage({ before, after, labels = ["Before", "After"], name, className }: Props) {
  return (
    <div
      data-stage
      className={cn("group/stage relative cursor-ew-resize touch-pan-y overflow-clip select-none noscript:cursor-auto", className)}
    >
      <div className="absolute inset-0">{before}</div>
      <div data-line-clip className="absolute inset-0 bg-background [clip-path:inset(0_0_0_var(--split))]">
        {after}
      </div>
      <input
        data-line-slider
        type="range"
        min={0}
        max={100}
        aria-label={`Divider between before and after: ${name}`}
        className="peer sr-only noscript:hidden shared:hidden"
      />
      {/* As wide as the stage, so moving it is a transform. */}
      <div data-line-move className="pointer-events-none absolute inset-0 translate-x-(--split) peer-focus-visible:[&>div>span]:ring-3">
        <Label className="-translate-x-[calc(100%+--spacing(3))]">{labels[0]}</Label>
        <Label className="translate-x-3">{labels[1]}</Label>
        <Seam handle className="inset-y-0 left-0 forced-color-adjust-none [&>span]:pointer-events-auto [&>span]:transition-[opacity,scale] [&>span]:duration-press [&>span]:ease-out [&>span]:hover:scale-106 group-data-held/stage:[&>span]:scale-94 noscript:[&>span]:hidden shared:hidden" />
      </div>
    </div>
  );
}

/** It is held to the line, and cut by the stage when there is no room left on its side. */
function Label({ className, children }: { className: string; children: string }) {
  return (
    <span
      className={cn(
        "absolute top-3 left-0 flex h-7 items-center rounded-control bg-capture-tag px-2.5 type-tag whitespace-nowrap text-on-capture-tag",
        className,
      )}
    >
      {children}
    </span>
  );
}
