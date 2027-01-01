import { useId } from "react";
import { Switch } from "../settings/Switch";

export function PlanSwitch({ label, help, checked, onChange }: { label: string; help: string; checked: boolean; onChange: (next: boolean) => void }) {
  const id = useId();
  return (
    <div className="adjust__row">
      <div className="field">
        <span id={`${id}label`}>{label}</span>
        <Switch checked={checked} onChange={onChange} labelledBy={`${id}label`} describedBy={`${id}help`} />
      </div>
      <p id={`${id}help`} className="muted">
        {help}
      </p>
    </div>
  );
}
