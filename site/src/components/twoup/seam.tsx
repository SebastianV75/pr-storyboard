import { ChevronsLeftRight } from "lucide-preact";
import { cn } from "cn";

/** The amber line between before and after. It stands where `--split` says. */
export function Seam({ handle, className }: { handle?: boolean; className?: string }) {
  return (
    <div
      className={cn("pointer-events-none absolute left-(--split) w-seam -translate-x-1/2 bg-seam", className)}
      aria-hidden="true"
    >
      {handle && (
        <span className="absolute top-1/2 left-1/2 grid size-10 -translate-1/2 place-items-center rounded-full bg-seam text-on-seam ring-capture-ring ring-offset-2 ring-offset-capture">
          <ChevronsLeftRight className="size-5" strokeWidth={1.75} />
        </span>
      )}
    </div>
  );
}
