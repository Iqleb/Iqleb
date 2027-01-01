const covers = (island: Element) => {
  const { position, display } = getComputedStyle(island);
  return position === "absolute" && display !== "none";
};

export function coverStage(body: HTMLElement, onCover: (island: Element | null) => void) {
  const follow = () => {
    const islands = [...body.children];
    const over = islands.find(covers) ?? null;
    for (const island of islands) island.toggleAttribute("inert", over !== null && island !== over);
    onCover(over);
  };
  follow();
  const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(follow);
  observer?.observe(body);
  return () => observer?.disconnect();
}
