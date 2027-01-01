const words = (text: string) =>
  text
    .normalize("NFKD")
    .toLowerCase()
    .replace(/\([^()]*\)/g, " ")
    .replace(/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}ー]/gu, " $& ")
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .join(" ");

export const nameHoldsLabel = (name: string, label: string) => ` ${words(name)} `.includes(` ${words(label)} `);
