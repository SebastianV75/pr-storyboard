import type { ComponentProps } from "preact"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

// Only the variants the site uses. A new one starts from the shadcn/ui version:
// npx shadcn@latest add button --diff
const buttonVariants = cva(
  "inline-flex shrink-0 items-center justify-center gap-2 rounded-control type-note text-center font-medium press outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "border border-transparent bg-primary text-primary-foreground hover:bg-primary/90",
        outline: "border text-foreground hover:bg-accent hover:text-accent-foreground",
        ghost: "hover:bg-accent hover:text-accent-foreground dark:hover:bg-accent/50",
      },
      size: {
        default: "h-9 px-4 py-2 whitespace-nowrap has-[>svg]:px-3",
        // With large text it takes a second line instead of leaving the screen.
        lg: "min-h-10 max-w-full px-6 py-2 has-[>svg]:px-4",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  ...props
}: ComponentProps<"button"> &
  VariantProps<typeof buttonVariants>) {
  return (
    <button
      data-slot="button"
      data-variant={variant}
      data-size={size}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
