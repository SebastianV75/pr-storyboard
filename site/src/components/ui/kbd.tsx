import type { ComponentProps } from "preact"
import { cn } from "cn"

function Kbd({ className, ...props }: ComponentProps<"kbd">) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        "pointer-events-none inline-flex h-5 w-fit min-w-5 items-center justify-center gap-1 rounded-focus type-data text-current opacity-75 select-none pointer-coarse:hidden",
        className
      )}
      {...props}
    />
  )
}

export { Kbd }
