import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter";
import "../styles/base.css";
import "../styles/windows.css";
import "../styles/hud.css";
import { answerWith } from "../api";
import { Answers } from "./answers.ts";
import { Demo } from "./Demo";

const answers = new Answers();
answerWith((path, body) => answers.answer(path, body));
createRoot(document.getElementById("root")!).render(<Demo />);
