// Copy Button from interior.dev, https://www.interior.dev/docs/copy-button (MIT, see LICENSE).
// Changed for Twoup: CSS moves it instead of Motion, which weighs 41 kB more. It takes its values
// from the tokens. The focus and the selection stay as they were when the old way of copying is
// used. What screen readers hear is outside the button, where they announce it. The button shows
// once it works.
import { useCallback, useEffect, useState } from "react";
import { cn } from "cn";

export type CopyStatus = "idle" | "copied" | "error";

/** For pages without the clipboard API, such as plain HTTP. */
function writeFallback(text: string): boolean {
  const focused = document.activeElement as HTMLElement | null;
  const selection = getSelection();
  const ranges = Array.from({ length: selection?.rangeCount ?? 0 }, (_, i) => selection!.getRangeAt(i));
  const area = document.createElement("textarea");
  area.value = text;
  area.readOnly = true;
  area.className = "fixed top-0 left-0 opacity-0";
  document.body.append(area);
  area.select();
  try {
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
    focused?.focus({ preventScroll: true });
    if (ranges.length > 0) {
      selection!.removeAllRanges();
      for (const range of ranges) selection!.addRange(range);
    }
  }
}

export function useCopyToClipboard(timeout = 2000) {
  const [status, setStatus] = useState<CopyStatus>("idle");
  /** Counts the copies, so copying again starts the wait again. */
  const [ticket, setTicket] = useState(0);

  const copy = useCallback(async (text: string) => {
    let ok = false;
    try {
      await navigator.clipboard.writeText(text);
      ok = true;
    } catch {
      ok = writeFallback(text);
    }
    setStatus(ok ? "copied" : "error");
    setTicket((t) => t + 1);
  }, []);

  useEffect(() => {
    if (ticket === 0) return;
    const id = setTimeout(() => setStatus("idle"), timeout);
    return () => clearTimeout(id);
  }, [ticket, timeout]);

  return { copy, status, ticket };
}

const faces = [
  ["idle", "Copy"],
  ["copied", "Copied"],
  ["error", "Failed"],
] as const;

interface FaceProps {
  status: CopyStatus;
  /** What it copies. */
  label: string;
  onClick?: () => void;
  className?: string;
}

/** The button in one of its states. Its width never changes. */
export function CopyFace({ status, label, onClick, className }: FaceProps) {
  return (
    <button
      type="button"
      data-slot="copy-button"
      data-status={status}
      onClick={onClick}
      aria-label={`${faces.find(([face]) => face === status)![1]}: ${label}`}
      className={cn(
        "press grid h-8 w-16 shrink-0 cursor-pointer touch-manipulation place-items-center rounded-control type-action text-soft select-none hover:text-foreground pointer-coarse:h-11 in-[astro-island[ssr]]:invisible noscript:hidden",
        // What a key does is immediate.
        "focus-visible:transition-none focus-visible:**:transition-none",
        className,
      )}
    >
      {faces.map(([face, text]) => (
        <span
          key={face}
          className={cn(
            "col-start-1 row-start-1 flex items-center gap-1 transition-[opacity,translate,filter] duration-state ease-out motion-reduce:transition-none",
            face !== status && "translate-y-0.75 opacity-0 blur-xs",
          )}
        >
          {face === "idle" && (
            <svg viewBox="0 0 14 14" className="size-3" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" aria-hidden="true">
              <path d="M4.75 4.75h7.5v7.5h-7.5zM9.25 4.75v-3h-7.5v7.5h3" />
            </svg>
          )}
          {face === "copied" && (
            <svg viewBox="0 0 14 14" className="size-3 text-good" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round">
              <path
                d="M2.9 7.4 5.6 10.1 11.1 4"
                pathLength="1"
                strokeDasharray="1"
                strokeDashoffset={status === "copied" ? 0 : 1}
                className="transition-[stroke-dashoffset] duration-state ease-out motion-reduce:transition-none"
              />
            </svg>
          )}
          {text}
        </span>
      ))}
    </button>
  );
}

export function CopyButton({ value, ...face }: { value: string } & Pick<FaceProps, "label" | "className">) {
  const { copy, status, ticket } = useCopyToClipboard();
  return (
    <>
      <CopyFace {...face} status={status} onClick={() => void copy(value)} />
      <span role="status" className="sr-only">
        {/* The key makes it new text each time, so copying again is announced too. */}
        <span key={ticket}>{status === "copied" ? "Copied" : status === "error" ? "Could not copy" : ""}</span>
      </span>
    </>
  );
}
