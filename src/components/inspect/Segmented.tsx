import { useRovingArrows } from "../../hooks/useRovingArrows";
import { Tooltip } from "../controls/Tooltip";

export function Segmented<T extends string>({
  label,
  items,
  value,
  onChange,
}: {
  label: string;
  items: readonly { value: T; label: string; unavailable?: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  const choose = (next: T) => {
    if (!items.find((item) => item.value === next)?.unavailable) onChange(next);
  };
  const onKeyDown = useRovingArrows(
    items.map((item) => item.value),
    value,
    choose,
  );
  return (
    <div className="seg" role="radiogroup" aria-label={label} onKeyDown={onKeyDown}>
      {items.map((item) => (
        <Tooltip key={item.value} label={item.unavailable ?? ""} disabled={!item.unavailable}>
          <button
            type="button"
            role="radio"
            className="seg__item"
            aria-checked={item.value === value}
            aria-disabled={item.unavailable ? true : undefined}
            aria-description={item.unavailable}
            tabIndex={item.value === value ? 0 : -1}
            onClick={() => choose(item.value)}
          >
            {item.label}
          </button>
        </Tooltip>
      ))}
    </div>
  );
}
