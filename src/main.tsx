import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

// Set by the Rust side, so the first paint already has the right colours.
document.documentElement.dataset.theme = (window as { __THEME__?: string }).__THEME__ ?? "dim";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
