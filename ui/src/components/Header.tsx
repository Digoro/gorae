import { Search } from "lucide-react";
import type { ReactNode } from "react";
import { useStore } from "../store";
import { Pill, type Tone } from "./ui";

export function enginePill(kind: string, progress: string): { tone: Tone; label: string } {
  switch (kind) {
    case "running": return { tone: "ok", label: "엔진 실행 중" };
    case "starting": return { tone: "warn", label: "시작하는 중…" };
    case "stopping": return { tone: "warn", label: "중지하는 중…" };
    case "maintenance": return { tone: "warn", label: progress || "관리 작업 중…" };
    case "error": return { tone: "bad", label: "엔진 오류" };
    default: return { tone: "mute", label: "엔진 중지됨" };
  }
}

export function Header({ title, search }: { title: ReactNode; search?: boolean }) {
  const { engine, engineBusy, query, setQuery, startEngine, stopEngine } = useStore();
  const pill = enginePill(engine.kind, engine.progress);
  const running = engine.kind === "running";
  return (
    <header className="flex flex-wrap items-center gap-3 border-b px-6 py-3.5" style={{ borderColor: "var(--line)" }}>
      <div className="min-w-0 flex-1">{title}</div>
      {search && (
        <div className="relative flex items-center">
          <Search size={16} className="absolute left-[11px]" color="var(--subtle)" aria-hidden="true" />
          <input
            type="search"
            aria-label="목록 검색"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="이름 또는 이미지로 검색"
            className="box-border w-[260px] max-w-full rounded-lg border py-2 pl-[34px] pr-3 text-sm"
            style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--fg)" }}
          />
        </div>
      )}
      <Pill tone={pill.tone}>{pill.label}</Pill>
      {running ? (
        <button className="btn" onClick={() => void stopEngine()} disabled={engineBusy}>엔진 중지</button>
      ) : (
        <button className="btn btn-primary" onClick={() => void startEngine()} disabled={engineBusy} style={{ opacity: engineBusy ? 0.6 : 1 }}>
          {engineBusy ? pill.label : "엔진 시작"}
        </button>
      )}
    </header>
  );
}

export function PageTitle({ children }: { children: ReactNode }) {
  return <h1 className="m-0 text-lg font-semibold">{children}</h1>;
}