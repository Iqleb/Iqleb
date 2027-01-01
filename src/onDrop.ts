import { beforeConvert } from "./beforeConvert";
import { isBetaRoute, needsAudioChoice, targetsFor } from "./formats";
import type { Translator } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import type { AudioOptions } from "./state";
import type { Routes } from "./targets";

type Opened = { path: string; info: DesktopInspection; audio: AudioOptions };
type OpenChoice = "encoding-choice" | "video" | "audio-choice";
type DropRefusal = "off" | "no-target" | "other-target" | "not-offered" | OpenChoice | "beta" | "loss";

export function openChoice({ path, info, audio }: Opened, target: string): OpenChoice | null {
  if (info.textReading?.encodingChoices) return "encoding-choice";
  if (info.video) return "video";
  return needsAudioChoice(path, info.format, target, audio) ? "audio-choice" : null;
}

export function dropRefusal(file: Opened, target: string, routes: Routes, t: Translator): DropRefusal | null {
  const { info } = file;
  const route = Object.hasOwn(routes, info.format) ? routes[info.format] : undefined;
  if (!route?.onDrop) return "off";
  if (target === "") return "no-target";
  if (target !== route.to) return "other-target";
  if (!targetsFor(info.format).includes(target)) return "not-offered";
  const choice = openChoice(file, target);
  if (choice) return choice;
  if (isBetaRoute(info.format, target)) return "beta";
  if (beforeConvert({ info, target, allFrames: false }, t).some((message) => message.tone === "loss")) return "loss";
  return null;
}
