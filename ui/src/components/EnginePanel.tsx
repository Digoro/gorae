import { Power, TriangleAlert } from "lucide-react";
import { useStore } from "../store";
import { Spinner } from "./ui";

/** 엔진이 실행 중이 아닐 때 목록 대신 보이는 안내 패널(시안: 중지됨 / 시작하는 중). */
export function EnginePanel() {
  const { engine, engineBusy, startEngine } = useStore();
  const busy = engine.kind === "starting" || engine.kind === "stopping" || engine.kind === "maintenance";
  const err = engine.kind === "error" ? engine.error : null;

  let title = "엔진이 중지되어 있습니다";
  let desc = "docker 명령과 이 목록을 쓰려면 엔진이 실행 중이어야 합니다.";
  if (engine.kind === "starting") {
    title = "엔진을 시작하는 중입니다";
    desc = `${engine.progress || "gorae 배포판에서 dockerd를 켜고 있습니다"}. 보통 몇 초 걸립니다. 처음 실행이면 엔진을 설치하느라 더 걸립니다.`;
  } else if (engine.kind === "stopping") {
    title = "엔진을 멈추는 중입니다";
    desc = engine.progress;
  } else if (engine.kind === "maintenance") {
    title = engine.progress || "관리 작업 중입니다";
    desc = "끝나면 자동으로 이어서 진행합니다.";
  } else if (err) {
    title = err.title;
    desc = err.hint;
  }

  return (
    <section
      className="flex flex-col items-center gap-3.5 rounded-2xl border border-dashed px-6 py-16 text-center"
      style={{ borderColor: "var(--line3)", background: "var(--surface)" }}
    >
      <div className="flex h-14 w-14 items-center justify-center rounded-2xl" style={{ background: err ? "var(--bad-bg)" : "var(--warn-bg)" }}>
        {busy ? <Spinner /> : err ? <TriangleAlert size={26} color="var(--bad)" aria-hidden="true" /> : <Power size={26} color="var(--warn)" aria-hidden="true" />}
      </div>
      <h2 className="m-0 text-lg font-semibold">{title}</h2>
      <p className="m-0 max-w-[460px]" style={{ color: "var(--muted)" }}>{desc}</p>
      {err?.detail && (
        <pre className="mono m-0 max-w-[560px] whitespace-pre-wrap break-all rounded-lg border px-3 py-2 text-left" style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--fg2)" }}>
          {err.detail}
        </pre>
      )}
      {!busy && (
        <button className="btn btn-primary mt-1.5 !px-[18px] !py-[9px]" onClick={() => void startEngine()} disabled={engineBusy}>
          {err ? "다시 시작" : "엔진 시작"}
        </button>
      )}
    </section>
  );
}