import { cn } from "cn";
import { useRef, useState } from "preact/hooks";
import { Button } from "@/components/ui/button";
import { looks } from "@/lib/sample";

/**
 * The buttons that choose the sample of the section, and what to notice in it. The captures are not
 * its own: it says which one shows with `data-shown` on what holds them.
 */
export function SampleSwitch() {
  const [chosen, setChosen] = useState(0);
  const root = useRef<HTMLDivElement>(null);

  function choose(index: number, event: MouseEvent) {
    const holder = root.current!.closest<HTMLElement>("[data-shown]")!;
    // What a key does is immediate. A click with no count comes from one.
    holder.toggleAttribute("data-instant", event.detail === 0);
    holder.dataset.shown = looks[index].sample;
    setChosen(index);
  }

  return (
    // The columns of the heading, so the line at its rest crosses neither the buttons nor the sentence.
    <div ref={root} className="grid gap-y-3 pt-4 wide:grid-cols-[var(--rest)_minmax(0,1fr)] wide:items-center">
      <div
        role="group"
        aria-label="Sample"
        className="relative mx-page grid grid-cols-3 rounded-block border wide:mr-half-gutter wide:w-fit noscript:hidden in-[astro-island[ssr]]:invisible"
      >
        {/* A third of the group, so moving it is a transform. */}
        <span
          data-switch-mark
          aria-hidden="true"
          className="absolute inset-y-0 left-0 w-1/3 p-0.5 transition-transform duration-state ease-in-out motion-reduce:transition-none group-data-instant/look:transition-none"
          style={{ transform: `translateX(${chosen * 100}%)` }}
        >
          <span className="block size-full rounded-control bg-foreground" />
        </span>
        {looks.map(({ sample, label }, i) => (
          <Button
            key={sample}
            type="button"
            variant="ghost"
            aria-pressed={i === chosen}
            onClick={(event) => choose(i, event)}
            className={cn(
              "relative h-11 px-1 whitespace-normal hover:bg-transparent wide:px-4 dark:hover:bg-transparent group-data-instant/look:transition-none",
              i === chosen ? "text-background hover:text-background forced-colors:underline" : "text-soft hover:text-foreground",
            )}
          >
            {label}
          </Button>
        ))}
      </div>
      {/* The three sentences share one place, so one fades into the next. */}
      <p aria-hidden="true" className="grid px-page type-note text-soft wide:col-start-2 wide:pl-half-gutter">
        {looks.map(({ sample, says }, i) => (
          <span
            key={sample}
            className={cn(
              "[grid-area:1/1] transition-[opacity,visibility] duration-state ease-out group-data-instant/look:transition-none",
              i !== chosen && "invisible opacity-0",
            )}
          >
            {says}
          </span>
        ))}
      </p>
      <p aria-live="polite" className="sr-only">
        {looks[chosen].says}
      </p>
    </div>
  );
}
