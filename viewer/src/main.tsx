import { createRoot } from "react-dom/client";
import "@fontsource/lilita-one/latin.css";
import "./styles/base.css";
import "./styles/windows.css";
import "./styles/hud.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(<App />);
