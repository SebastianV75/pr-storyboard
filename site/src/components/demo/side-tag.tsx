import { cn } from "cn";

/**
 * Says which side of the seam is which, and shows all of it when pressed. It is held to the seam,
 * and cut by the stage when there is no room left on that side. With the keyboard on it, it comes
 * back into view.
 */
export function SideTag({ side, onClick }: { side: "before" | "after"; onClick?: () => void }) {
  const before = side === "before";
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={before ? "Show all of before" : "Show all of after"}
      className={cn(
        "noscript:hidden absolute bottom-3 left-(--split) flex h-7 cursor-pointer items-center rounded-control bg-capture-tag px-2.5 type-tag text-on-capture-tag outline-none hover:bg-capture-tag-hover focus-visible:z-over focus-visible:ring-3 focus-visible:ring-capture-ring",
        before
          ? "-translate-x-[calc(100%+--spacing(3))] focus-visible:left-[max(var(--split),--spacing(21))]"
          : "translate-x-3 focus-visible:left-[min(var(--split),calc(100%---spacing(19)))]",
      )}
    >
      {before ? "Before" : "After"}
    </button>
  );
}
