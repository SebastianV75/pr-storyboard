import { useState } from "preact/hooks";
import { RollingNumber } from "@/components/line/rolling-number";
import { TypedLine } from "@/components/line/typed-line";
import { Button } from "@/components/ui/button";

/** The pieces an island plays by itself, as the Answer section does. */
export function Pieces() {
  const [play, setPlay] = useState(false);
  return (
    <div>
      <Button variant="outline" onClick={() => setPlay(!play)}>
        {play ? "Start over" : "Play"}
      </Button>
      <p className="type-code">
        <TypedLine text="twoup add --repo acme/console --pr 482" time={500} play={play} />
      </p>
      <p className="type-paired">
        <RollingNumber from={1284} to={4} play={play} /> rows
      </p>
    </div>
  );
}
