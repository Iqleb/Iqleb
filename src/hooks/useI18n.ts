import { createContext, useContext } from "react";
import { makeTranslator, type Translator } from "../i18n";

export const I18nContext = createContext<Translator>(makeTranslator("en"));

export const useT = (): Translator => useContext(I18nContext);
