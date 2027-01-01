import type { TKey, Translator } from "./i18n";

export const COVER_FIELD = "cover art";

const TAG_KEYS: Readonly<Record<string, TKey>> = {
  title: "tagTitle",
  artist: "tagArtist",
  album: "tagAlbum",
  "album artist": "tagAlbumArtist",
  track: "tagTrack",
  disc: "tagDisc",
  year: "tagYear",
  genre: "tagGenre",
  comment: "tagComment",
  [COVER_FIELD]: "tagCover",
};

export const isKnownTag = (field: string): boolean => Object.hasOwn(TAG_KEYS, field);

export const tagName = (field: string, t: Translator): string => (isKnownTag(field) ? t(TAG_KEYS[field]) : field);
