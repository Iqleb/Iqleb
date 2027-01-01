import type { DesktopInspection, VideoInspection, VideoPlan, VideoStreamInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";

const base = {
  bitrateBps: null,
  width: null,
  height: null,
  frameRate: null,
  rotationDegrees: null,
  colorRange: null,
  hdr: null,
  sampleRate: null,
  channels: null,
  editListSegments: 0,
};

const STREAMS: VideoStreamInspection[] = [
  { ...base, index: 0, kind: "video", codec: "H.264", selected: true, width: 1920, height: 1080 },
  { ...base, index: 1, kind: "audio", codec: "AAC", selected: true, sampleRate: 48000, channels: 2 },
  { ...base, index: 2, kind: "audio", codec: "Opus", selected: false, sampleRate: 48000, channels: 6 },
  { ...base, index: 3, kind: "subtitle", codec: "other", selected: false },
];

export const VIDEO: VideoInspection = {
  container: "mkv",
  durationSeconds: 60,
  bitrateBps: null,
  streams: STREAMS,
  chapterCount: 0,
  metadataCount: 0,
  remuxTargets: ["mp4", "mov"],
};

export const videoInfo = (): DesktopInspection => inspection({
  format: "mkv",
  family: "video",
  fileBytes: 10_000_000,
  video: VIDEO,
});

export const REMUX_PLAN: VideoPlan = {
  outcome: "remux",
  target: "MP4",
  tier: "beta",
  copies: [
    { index: 0, kind: "video", codec: "H.264" },
    { index: 2, kind: "audio", codec: "Opus" },
  ],
  leftOut: [
    { index: 1, kind: "audio", codec: "AAC" },
    { index: 3, kind: "subtitle", codec: "other" },
  ],
  chapters: 0,
  metadata: 0,
  refusal: null,
  warnings: [],
};

export const REFUSED_PLAN: VideoPlan = {
  ...REMUX_PLAN,
  outcome: "refuse",
  tier: null,
  copies: [],
  leftOut: [],
  refusal: {
    kind: "video-refused",
    message: "Cannot write 'x.webm': WebM cannot carry H.264 streams.",
    fields: { refusal: "video-codec-not-carried" },
  },
};
