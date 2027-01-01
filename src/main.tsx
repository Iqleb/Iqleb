import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { loadMessages } from "./i18n";
import { applyLang, storedLang } from "./language";
import { loadAppInfo } from "./platform";
import { applyTheme, storedTheme } from "./theme";
import { completeInput } from "./webkitInput";
import { speakChanges } from "./webkitSpeech";
import "./styles/index.css";

applyTheme(storedTheme());
applyLang(storedLang());

void Promise.all([loadAppInfo(), loadMessages(storedLang()).catch(() => {})]).then(() => {
  completeInput();
  speakChanges();
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
});
