import type { ComponentChildren, Ref, RefObject } from "preact";
import { useRef } from "preact/hooks";
import { Capture } from "@/components/demo/capture";
import { ChangedPart } from "@/components/demo/changed-part";
import { SideTag } from "@/components/demo/side-tag";
import { type SeamControl, START } from "@/components/demo/use-seam";
import { Seam } from "@/components/twoup/seam";
import { parts, type Revision } from "@/lib/sample";
import { told } from "@/lib/told";

interface Props {
  seam: SeamControl;
  revision: Revision;
  /** The part that changed being pointed at. */
  part: number | null;
  stage: RefObject<HTMLDivElement | null>;
  /** The capture itself, which on a phone is wider than the stage. */
  frame: RefObject<HTMLDivElement | null>;
}

/** The two captures, one over the other, and the seam that uncovers them. */
export function Stage({ seam: { range, dragging, split, put, settle, glide }, revision, part, stage, frame }: Props) {
  /** Where a finger landed, until it moves sideways. */
  const touch = useRef<[number, number] | null>(null);

  function drag(e: { clientX: number }) {
    const box = stage.current!.getBoundingClientRect();
    put(((e.clientX - box.left) / box.width) * 100);
  }

  return (
    <div
      ref={stage}
      data-stage
      className="relative h-101 cursor-ew-resize touch-pan-y overflow-clip select-none rounded-frame bg-capture sm:aspect-capture sm:h-auto"
      onPointerDown={(e) => {
        if (e.button !== 0 || (e.target as Element).closest("button")) return;
        settle();
        dragging.current = true;
        // So the shortcuts work after dragging too.
        range.current?.focus({ preventScroll: true });
        e.currentTarget.setPointerCapture(e.pointerId);
        // On touch, wait for a sideways move: the first contact may be the start of a scroll.
        touch.current = e.pointerType === "touch" ? [e.clientX, e.clientY] : null;
        if (!touch.current) drag(e);
      }}
      onLostPointerCapture={() => {
        dragging.current = false;
      }}
      onMouseDown={(e) => (e.target as Element).closest("button") || e.preventDefault()}
      onPointerMove={(e) => {
        if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
        if (touch.current) {
          const [dx, dy] = [e.clientX - touch.current[0], e.clientY - touch.current[1]].map(Math.abs);
          if (dx < 6 || dx < dy) return;
          touch.current = null;
        }
        drag(e);
      }}
    >
      <Side>
        <Capture />
      </Side>
      <div className="absolute inset-0 [clip-path:inset(0_0_0_var(--split))]">
        <Side inner={frame}>
          <Capture after={revision} />
          {parts[revision].map((rect, i) => (
            <ChangedPart key={rect.join()} rect={rect} on={part === i} />
          ))}
        </Side>
      </div>

      <input
        ref={range}
        type="range"
        min={0}
        max={100}
        defaultValue={START}
        aria-label="Divider between before and after"
        aria-valuetext={told(START)}
        className="peer sr-only"
        onInput={(e) => {
          settle();
          put(Number(e.currentTarget.value));
        }}
        onKeyDown={(e) => {
          const by = { ArrowLeft: -4, ArrowDown: -4, ArrowRight: 4, ArrowUp: 4 }[e.key];
          if (!by) return;
          e.preventDefault();
          settle();
          put(split.current + by);
        }}
      />
      <Seam handle className="inset-y-0 forced-color-adjust-none peer-focus-visible:[&>span]:ring-3" />
      <SideTag side="before" onClick={() => glide(100)} />
      <SideTag side="after" onClick={() => glide(0)} />
    </div>
  );
}

/** A capture that fills the stage. On narrow screens it keeps a readable size and shows its right side. */
function Side({ inner, children }: { inner?: Ref<HTMLDivElement>; children: ComponentChildren }) {
  return (
    <div ref={inner} className="absolute top-0 right-0 aspect-capture h-90 sm:h-full">
      {children}
    </div>
  );
}
