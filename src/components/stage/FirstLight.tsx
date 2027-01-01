import { useEffect, useRef, useState } from "react";
import { LIGHT_OUT_MS } from "../../motion";

type LightState = "waiting" | "on" | "leaving" | "off";

export function FirstLight({
  loaded,
  seen,
  idle,
  dragging,
  onSeen,
}: {
  loaded: boolean;
  seen: boolean;
  idle: boolean;
  dragging: boolean;
  onSeen: () => void;
}) {
  const [state, setState] = useState<LightState>("waiting");
  const [hidden, setHidden] = useState(() => document.hidden);
  const recorded = useRef(false);

  useEffect(() => {
    if (!loaded) return;
    if (hidden) {
      setState((current) => (current === "waiting" ? current : "off"));
      return;
    }
    if (idle) {
      setState("on");
      if (!seen && !recorded.current) {
        recorded.current = true;
        onSeen();
      }
      return;
    }
    setState((current) => (current === "on" ? "leaving" : "off"));
  }, [loaded, seen, idle, hidden, onSeen]);

  useEffect(() => {
    if (state !== "leaving") return;
    const timer = window.setTimeout(() => setState("off"), LIGHT_OUT_MS);
    return () => window.clearTimeout(timer);
  }, [state]);

  useEffect(() => {
    const update = () => setHidden(document.hidden);
    document.addEventListener("visibilitychange", update);
    return () => document.removeEventListener("visibilitychange", update);
  }, []);

  if (state !== "on" && state !== "leaving") return null;
  return (
    <div
      className="light"
      aria-hidden="true"
      data-leaving={state === "leaving" ? "" : undefined}
      data-dragging={dragging ? "" : undefined}
    >
      <i className="light__green" />
      <i className="light__red" />
      <i className="light__band" />
      <i className="light__rim" />
    </div>
  );
}
