import { cn } from "cn";
import { diff } from "@/lib/sample";

const sign = { same: " ", added: "+", removed: "-" };

/**
 * The diff of the sample pull request: real text, always dark. Its lines never wrap; what holds it
 * cuts them.
 */
export function Diff({ className }: { className?: string }) {
  return (
    <pre className={cn("size-full overflow-clip bg-diff type-diff text-diff-text", className)}>
      <code className="block font-[inherit]">
        {diff.map(([kind, text], i) => (
          <span
            key={i}
            className={cn(
              "block px-page",
              (kind === "file" || kind === "gap") && "text-diff-soft",
              kind === "added" && "bg-diff-added",
              kind === "removed" && "bg-diff-removed",
            )}
          >
            {kind === "file" || kind === "gap" ? text : `${sign[kind]} ${text}`}
          </span>
        ))}
      </code>
    </pre>
  );
}
