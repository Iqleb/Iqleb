import { platform } from "./platform";

const MOUSE = { pointerId: 1, pointerType: "mouse", isPrimary: true, bubbles: true, cancelable: true, composed: true };

export function completeInput() {
  if (platform() !== "linux") return;
  const { focus } = HTMLElement.prototype;
  let pointed = false;
  let typing = false;
  document.addEventListener("pointerdown", () => { pointed = true; typing = false; }, true);
  document.addEventListener("keydown", ({ ctrlKey, altKey, metaKey }) => { typing ||= !(ctrlKey || altKey || metaKey); }, true);
  document.addEventListener(
    "mousedown",
    ({ target, button, buttons, clientX, clientY }) => {
      if (!pointed) target?.dispatchEvent(new PointerEvent("pointerdown", { ...MOUSE, button, buttons, clientX, clientY }));
      pointed = false;
    },
    true,
  );
  HTMLElement.prototype.focus = function (options) {
    focus.call(this, typing ? { ...options, focusVisible: true } : options);
  };
}
