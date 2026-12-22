import type { ComponentChildren } from "preact";
import { Kbd } from "@/components/ui/kbd";

/** The key that does the same as the button it is in. Screen readers get it from aria-keyshortcuts. */
export function Shortcut({ children }: { children: ComponentChildren }) {
  return <Kbd aria-hidden="true">{children}</Kbd>;
}
