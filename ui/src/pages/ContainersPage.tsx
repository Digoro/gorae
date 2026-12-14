import { Check, Copy } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { EnginePanel } from "../components/EnginePanel";
import { Header, PageTitle } from "../components/Header";
import { Badge, Dot, toneOf } from "../components/ui";
import { useStore } from "../store";

const COLS = "minmax(150px,1.2fr) minmax(170px,1.4fr) 150px 100px 90px 150px";

export function ContainersPage() {
  const { engine, containers, images, query, loading, listError, go } = useStore();
  const [copied, setCopied] = useState("");
  const timer = useRef<number | undefined>(undefined);

  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => containers.filter((c) => !q || `${c.name} ${c.image}`.toLowerCase().includes(q)),
    [containers, q],
  );
  const runCount = containers.filter((c) => c.state.kind === "running").length;

  const copy = (id: string, full: string) => {
    void navigator.clipboard?.writeText(full);
    setCopied(id);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopied(""), 1200);
  };

  return (
    <>
      <Header title={<PageTitle>컨테이너</PageTitle>} search={engine.kind === "running"} />
      <main className="flex flex-col gap-5 p-6">
        {engine.kind !== "running" ? (
          <EnginePanel />
        ) : (
          <>
            {listError && <div role="alert" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: "var(--bad)", background: "var(--bad-bg)" }}>목록을 읽지 못했습니다: {listError}</div>}
            <div className="flex flex-wrap gap-4">
              <Stat label="실행 중" value={String(runCount)} color="var(--ok)" />
              <Stat label="중지됨" value={String(containers.length - runCount)} />
              <Stat label="이미지 사용량" value={images.total_label.split(" ")[0]} unit={images.total_label.split(" ")[1]} />
            </div>
            <section className="card overflow-hidden">
              <div className="overflow-x-auto">
                <div role="table" aria-label="컨테이너 목록" style={{ minWidth: 880 }}>
                  <div role="row" className="row hd" style={{ gridTemplateColumns: COLS }}>
                    {["이름", "이미지", "상태", "포트", "생성", "ID"].map((h) => <div key={h} role="columnheader">{h}</div>)}
                  </div>
                  {shown.map((c) => {
                    const tone = toneOf(c.state.kind);
                    return (
                      <div role="row" key={c.id} className="row" style={{ gridTemplateColumns: COLS }}>
                        <div role="cell" className="flex items-center gap-2.5 font-medium">
                          <Dot tone={tone} />
                          <button className="link truncate" onClick={() => go({ name: "detail", id: c.id })} title={c.name}>{c.name}</button>
                        </div>
                        <div role="cell" className="mono truncate" style={{ color: "var(--fg2)" }} title={c.image}>{c.image}</div>
                        <div role="cell"><Badge tone={tone}>{c.state.label}</Badge></div>
                        <div role="cell" className="mono" style={{ color: "var(--fg2)" }}>{c.ports}</div>
                        <div role="cell" style={{ color: "var(--muted)" }}>{c.created}</div>
                        <div role="cell" className="flex items-center gap-2">
                          <span className="mono" style={{ color: "var(--muted)" }}>{c.short_id}</span>
                          <button className="icon-btn" aria-label="ID 복사" onClick={() => copy(c.id, c.id)}>
                            {copied === c.id ? <Check size={15} color="var(--ok)" strokeWidth={2.2} /> : <Copy size={15} strokeWidth={2} />}
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
              {containers.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>
                  {loading ? "목록을 불러오는 중입니다…" : "컨테이너가 없습니다. docker run 으로 만들면 여기에 나타납니다."}
                </div>
              )}
              {containers.length > 0 && shown.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>'{query}'와 일치하는 컨테이너가 없습니다</div>
              )}
              <div className="flex flex-wrap justify-between gap-2 border-t px-4 py-2.5 text-xs" style={{ borderColor: "var(--line)", color: "var(--subtle)" }}>
                <span>{shown.length}개 표시 · 전체 {containers.length}개</span>
                <span className="inline-flex items-center gap-1.5"><span className="h-1.5 w-1.5 rounded-full" style={{ background: "var(--ok)" }} />이벤트 구독 중 · 변경 시 자동 갱신</span>
              </div>
            </section>
          </>
        )}
      </main>
    </>
  );
}

function Stat({ label, value, unit, color }: { label: string; value: string; unit?: string; color?: string }) {
  return (
    <div className="card min-w-[180px] flex-1 p-4">
      <div className="text-[13px]" style={{ color: "var(--muted)" }}>{label}</div>
      <div className="mt-1 text-[28px] font-semibold" style={{ color }}>
        {value}
        {unit && <span className="ml-1 text-[15px] font-medium" style={{ color: "var(--muted)" }}>{unit}</span>}
      </div>
    </div>
  );
}