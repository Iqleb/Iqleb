import { useId } from "react";

const REGULAR = {
  stroke: 72,
  green: "112,128 208,256 112,384",
  warm: "400,128 304,256 400,384",
  greenLine: { x1: 112, y1: 128, x2: 208, y2: 384 },
  warmLine: { x1: 400, y1: 128, x2: 304, y2: 384 },
};

const OPTICAL = {
  stroke: 64,
  green: "64,96 192,256 64,416",
  warm: "448,96 320,256 448,416",
  greenLine: { x1: 64, y1: 96, x2: 192, y2: 416 },
  warmLine: { x1: 448, y1: 96, x2: 320, y2: 416 },
};

const STOPS = {
  g: ["--iq-green-light", "--iq-green-core", "--iq-green-deep"],
  w: ["--iq-red-light", "--iq-red-core", "--iq-red-deep"],
};

export function Logo({ size = 28 }: { size?: number }) {
  const id = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const mark = size <= 20 ? OPTICAL : REGULAR;
  const stroke = {
    fill: "none",
    strokeWidth: mark.stroke,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
  return (
    <svg
      className="logo"
      width={size}
      height={size}
      viewBox="0 0 512 512"
      focusable="false"
      aria-hidden
    >
      <defs>
        {(["g", "w"] as const).map((key) => (
          <linearGradient
            key={key}
            id={`${id}-${key}`}
            gradientUnits="userSpaceOnUse"
            {...(key === "g" ? mark.greenLine : mark.warmLine)}
          >
            {STOPS[key].map((token, i) => (
              <stop key={token} offset={i / 2} style={{ stopColor: `var(${token})` }} />
            ))}
          </linearGradient>
        ))}
      </defs>
      <polyline points={mark.green} stroke={`url(#${id}-g)`} {...stroke} />
      <polyline points={mark.warm} stroke={`url(#${id}-w)`} {...stroke} />
    </svg>
  );
}
