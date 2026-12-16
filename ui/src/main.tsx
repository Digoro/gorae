import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// 본문 글꼴(docs/BRAND.md): Noto Sans KR 400/700. 번들에 포함하고 필요한 문자 집합(라틴, 한글)과 굵기만 불러온다.
import "@fontsource/noto-sans-kr/latin-400.css";
import "@fontsource/noto-sans-kr/latin-700.css";
import "@fontsource/noto-sans-kr/korean-400.css";
import "@fontsource/noto-sans-kr/korean-700.css";
import "./styles.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
