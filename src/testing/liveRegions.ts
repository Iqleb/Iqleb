const LIVE = "[role=status], [role=alert], [aria-live=polite], [aria-live=assertive]";

const texts = () => new Map([...document.querySelectorAll(LIVE)].map((region) => [region, region.textContent ?? ""]));

export function heard(step: () => void): string[] {
  const before = texts();
  step();
  return [...texts()].flatMap(([region, text]) => (text !== "" && text !== before.get(region) ? [text] : []));
}
