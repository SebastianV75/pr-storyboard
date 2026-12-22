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
  const asked = useRef<AbortController>(null);
  const ask = () => {
    asked.current = new AbortController();
    void wipe(root.current, () => setLanded(true), asked.current.signal);
  };
  const reset = () => {
    asked.current?.abort();
    setLanded(false);
  };
  return (
    <div ref={root}>
      <Stage name="answer" className="mid" before={<Capture />} after={<Capture after={landed ? 2 : 1} />} />
      <Button onClick={landed ? reset : ask}>{landed ? "Start over" : "Request changes"}</Button>
      <p>
        <RollingNumber from={1284} to={4} play={landed} /> rows
      </p>
    </div>
  );
}
