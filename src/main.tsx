import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import App from "./App";
import { NoticeWindow } from "./components/NoticeWindow";
import { ErrorBoundary } from "./components/ErrorBoundary";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      {/* The same page serves both windows; the small notice window draws only the notices. */}
      {getCurrentWebviewWindow().label === "notice" ? <NoticeWindow /> : <App />}
    </ErrorBoundary>
  </StrictMode>,
);
