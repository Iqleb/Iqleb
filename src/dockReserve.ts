const LEAST_ROOM = 36;

const covers = (dock: Element, focused: Element, room: number) => {
  const [bar, box] = [dock.getBoundingClientRect(), focused.getBoundingClientRect()];
  return box.height <= room && box.bottom > bar.top && box.top < bar.bottom;
};

export function reserveDockSpace(dock: HTMLElement | null) {
  const app = dock?.closest<HTMLElement>(".app");
  if (!dock || !app || typeof ResizeObserver === "undefined") return undefined;
  const host = app.closest<HTMLElement>(".stage") ?? app;
  const reserve = () => {
    host.style.setProperty("--dock-h", `${dock.offsetHeight}px`);
    const room = app.clientHeight - dock.offsetHeight;
    const flows = room < LEAST_ROOM;
    dock.toggleAttribute("data-flows", flows);
    const focused = document.activeElement!;
    if (dock.contains(focused) ? flows : app.contains(focused) && covers(dock, focused, room)) focused.scrollIntoView({ block: "nearest" });
  };
  const observer = new ResizeObserver(reserve);
  observer.observe(dock);
  observer.observe(app);
  reserve();
  return () => {
    observer.disconnect();
    host.style.removeProperty("--dock-h");
  };
}
