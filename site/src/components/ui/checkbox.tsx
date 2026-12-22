import { cn } from "cn"
import type { PartialInputHTMLAttributes } from "preact"

/** Looks like the shadcn/ui one, on the browser's own checkbox, so it needs no script. */
function Checkbox({ className, ...props }: Omit<PartialInputHTMLAttributes<HTMLInputElement>, "type" | "role">) {
  return (
    <input
      type="checkbox"
      data-slot="checkbox"
      className={cn(
        "size-4 shrink-0 accent-primary outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background",
        className
      )}
      {...props}
    />
  )
}

export { Checkbox }
