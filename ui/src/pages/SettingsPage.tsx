import type { ReactNode } from "react";
import { Header, PageTitle, enginePill } from "../components/Header";
import { Pill } from "../components/ui";
import { useStore, type Theme } from "../store";

// MVP(4단계) 범위: 테마, 엔진 상태·주소·재시작, 정보.
// 로그인 시 시작, 트레이, 배포판 위치, 디스크 정리, Docker 연동은 5·6단계에서 이 화면에 추가한다.
export function SettingsPage() {
  const { engine, engineBusy, theme, setTheme, restartEngine, overview } = useStore();
  const pill = enginePill(engine.kind, engine.progress);
  const running = engine.kind === "running";
  return (
    <>
      <Header title={<PageTitle>설정</PageTitle>} />
      <main className="flex max-w-[860px] flex-col gap-6 p-6">
        <Section title="일반">
          <div className="kv">
            <span><div>테마</div><div className="hint">화면 색상 모드</div></span>
            <span role="group" aria-label="테마 선택" className="inline-flex gap-0.5 rounded-[9px] border p-[3px]" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
              {(["dark", "light"] as Theme[]).map((t) => (
                <button
                  key={t}
                  aria-pressed={theme === t}
                  onClick={() => setTheme(t)}
                  className="rounded-[7px] border-0 px-3.5 py-1.5 text-[13px] font-medium"
                  style={{ background: theme === t ? "var(--nav-on)" : "transparent", color: theme === t ? "var(--fg)" : "var(--muted)" }}
                >
                  {t === "dark" ? "다크" : "라이트"}
                </button>
              ))}
            </span>
          </div>
        </Section>

        <Section title="엔진">
          <div className="kv"><span className="k">상태</span><Pill tone={pill.tone}>{pill.label}</Pill></div>
          <div className="kv"><span className="k">접속 주소</span><span className="mono">127.0.0.1:{engine.port}</span></div>
          <div className="kv">
            <span><div>엔진 재시작</div><div className="hint">실행 중인 컨테이너는 정책에 따라 다시 시작됩니다</div></span>
            <button className="btn" onClick={() => void restartEngine()} disabled={engineBusy} style={{ opacity: engineBusy ? 0.6 : 1 }}>
              {engineBusy ? (engine.kind === "starting" || engine.kind === "stopping" ? "재시작 중…" : "처리 중…") : "재시작"}
            </button>
          </div>
        </Section>

        <Section title="정보">
          <div className="kv"><span className="k">Gorae 버전</span><span className="mono">{overview?.app_version ?? "0.1.0"}</span></div>
          <div className="kv"><span className="k">Docker Engine</span><span className="mono">{running && overview?.engine_version ? overview.engine_version : "—"}</span></div>
          <div className="kv"><span className="k">로그 폴더</span><span className="mono break-all text-right">{overview?.log_dir ?? "%LOCALAPPDATA%\\gorae\\logs"}</span></div>
        </Section>
      </main>
    </>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="sec">{title}</h2>
      <div className="card px-[18px] py-1.5">{children}</div>
    </section>
  );
}