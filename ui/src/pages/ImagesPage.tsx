import { useMemo } from "react";
import { EnginePanel } from "../components/EnginePanel";
import { Header, PageTitle } from "../components/Header";
import { Badge } from "../components/ui";
import { useStore } from "../store";

const COLS = "minmax(120px,1fr) minmax(130px,1fr) 140px 90px 100px 100px";

export function ImagesPage() {
  const { engine, images, query, loading, listError } = useStore();
  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => images.rows.filter((i) => !q || `${i.repo}:${i.tag}`.toLowerCase().includes(q)),
    [images.rows, q],
  );
  return (
    <>
      <Header title={<PageTitle>이미지</PageTitle>} search={engine.kind === "running"} />
      <main className="flex flex-col gap-5 p-6">
        {engine.kind !== "running" ? (
          <EnginePanel />
        ) : (
          <>
            {listError && <div role="alert" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: "var(--bad)", background: "var(--bad-bg)" }}>목록을 읽지 못했습니다: {listError}</div>}
            <section className="card overflow-hidden">
              <div className="overflow-x-auto">
                <div role="table" aria-label="이미지 목록" style={{ minWidth: 760 }}>
                  <div role="row" className="row hd" style={{ gridTemplateColumns: COLS }}>
                    {["저장소", "태그", "이미지 ID", "크기", "생성", "사용"].map((h) => <div key={h} role="columnheader">{h}</div>)}
                  </div>
                  {shown.map((im) => (
                    <div role="row" key={`${im.id}-${im.repo}:${im.tag}`} className="row" style={{ gridTemplateColumns: COLS }}>
                      <div role="cell" className="truncate font-medium" title={im.repo}>{im.repo}</div>
                      <div role="cell"><span className="mono rounded-md px-2 py-0.5" style={{ background: "var(--tag)", color: "var(--fg2)" }}>{im.tag}</span></div>
                      <div role="cell" className="mono" style={{ color: "var(--muted)" }}>{im.short_id}</div>
                      <div role="cell" className="mono" style={{ color: "var(--fg2)" }}>{im.size_label}</div>
                      <div role="cell" style={{ color: "var(--muted)" }}>{im.created}</div>
                      <div role="cell"><Badge tone={im.in_use ? "ok" : "mute"}>{im.in_use ? "사용 중" : "미사용"}</Badge></div>
                    </div>
                  ))}
                </div>
              </div>
              {images.rows.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>
                  {loading ? "목록을 불러오는 중입니다…" : "이미지가 없습니다. docker pull 로 받으면 여기에 나타납니다."}
                </div>
              )}
              {images.rows.length > 0 && shown.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>'{query}'와 일치하는 이미지가 없습니다</div>
              )}
              <div className="border-t px-4 py-2.5 text-xs" style={{ borderColor: "var(--line)", color: "var(--subtle)" }}>
                {shown.length}개 표시 · 전체 {images.rows.length}개
              </div>
            </section>
          </>
        )}
      </main>
    </>
  );
}