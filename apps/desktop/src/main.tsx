import { createRoot } from "react-dom/client";
import { App } from "./app.tsx";
import { start } from "./data.ts";
import { loadSettings } from "./settings.ts";
import "./styles.css";

const root = document.getElementById("root");
if (root) {
  await loadSettings();
  createRoot(root).render(<App />);
  void start();
}
