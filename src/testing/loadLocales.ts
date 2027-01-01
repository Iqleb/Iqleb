import { LANGUAGES, loadMessages } from "../locales";

await Promise.all(Object.keys(LANGUAGES).map(loadMessages));
