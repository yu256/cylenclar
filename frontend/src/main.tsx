import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "@/App";
import { registerAppServiceWorker } from "./features/pwa";
import "@/index.css";

const container = document.getElementById("root");

if (!container) {
  throw new Error("Root container was not found.");
}

registerAppServiceWorker();

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
