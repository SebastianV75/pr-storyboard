import { useRef, useState } from "preact/hooks";
import { Capture } from "@/components/demo/capture";
import { RollingNumber } from "@/components/line/rolling-number";
import { Stage } from "@/components/line/stage";
import { Button } from "@/components/ui/button";
import { wipe } from "@/lib/line";

/** How a section with state asks for one wipe: the second revision arrives while the line covers it. */
export function Wipe() {
  const root = useRef<HTMLDivElement>(null);
  const [landed, setLanded] = useState(false);
  return (
    <div ref={root}>
      <Stage name="answer" className="mid" before={<Capture />} after={<Capture after={landed ? 2 : 1} />} />
      <Button onClick={() => (landed ? setLanded(false) : wipe(root.current, () => setLanded(true)))}>{landed ? "Start over" : "Request changes"}</Button>
      <p>
        <RollingNumber from={1284} to={4} play={landed} /> rows
      </p>
    </div>
  );
}
