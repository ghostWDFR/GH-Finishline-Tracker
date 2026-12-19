import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import App from "./App";
import { NoticeWindow } from "./components/NoticeWindow";
import { QuickEntryWindow } from "./components/QuickEntryWindow";
import { ErrorBoundary } from "./components/ErrorBoundary";
import "./styles.css";

const LABEL = getCurrentWebviewWindow().label;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      {/* The same page serves every window; the small notice and quick entry windows draw only themselves. */}
      {LABEL === "notice" ? <NoticeWindow /> : LABEL === "quick" ? <QuickEntryWindow /> : <App />}
    </ErrorBoundary>
  </StrictMode>,
);
