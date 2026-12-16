import { Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { api } from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { EnginePanel } from "../components/EnginePanel";
import { Header, PageTitle } from "../components/Header";
import { Alert, Badge } from "../components/ui";
import { errorText, formatSize } from "../format";
import { useStore } from "../store";
import type { VolumeRow } from "../types";

const COLS = "minmax(180px,1.4fr) 80px minmax(160px,1.4fr) 110px 56px";

export function VolumesPage() {
  const { engine, volumes, query, loading, listError } = useStore();
  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => volumes.filter((v) => !q || `${v.name} ${v.used_by.join(" ")}`.toLowerCase().includes(q)),
    [volumes, q],
  );
  const [pending, setPending] = useState<VolumeRow | null>(null);
  const [confirmPrune, setConfirmPrune] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const strayCount = volumes.filter((v) => v.anonymous && v.used_by.length === 0).length;

  const remove = async () => {
    const v = pending;
    if (!v) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.volumeRemove(v.name);
      setNotice(`볼륨 ${label(v)}을(를) 삭제했습니다`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setPending(null);
      setBusy(false);
    }
  };

  const prune = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const [n, freed] = await api.volumesPrune();
      setNotice(n > 0 ? `쓰이지 않는 익명 볼륨 ${n}개를 정리했습니다 (${formatSize(freed)} 확보)` : "정리할 익명 볼륨이 없습니다");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setConfirmPrune(false);
      setBusy(false);
    }
  };

  return (
    <>
      <Header title={<PageTitle>볼륨</PageTitle>} search={engine.kind === "running"} />
      <main className="flex flex-col gap-5 p-6">
        {engine.kind !== "running" ? (
          <EnginePanel />
        ) : (
          <>
            {listError && <div role="alert" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: "var(--bad)", background: "var(--bad-bg)" }}>목록을 읽지 못했습니다: {listError}</div>}
            {error && <Alert tone="bad"><span style={{ whiteSpace: "pre-wrap" }}>{error}</span></Alert>}
            {notice && <Alert tone="ok">{notice}</Alert>}

            <section className="card flex flex-wrap items-center gap-3 p-4" aria-label="볼륨 안내">
              <p className="min-w-[260px] flex-1 text-[13px]" style={{ color: "var(--muted)" }}>
                볼륨은 컨테이너를 지워도 남는 데이터 저장소입니다(DB 데이터 등). 볼륨을 삭제하면 안의 데이터가 사라지며 되돌릴 수 없습니다.
              </p>
              <button className="btn" disabled={busy || strayCount === 0} style={{ opacity: busy || strayCount === 0 ? 0.5 : 1 }} onClick={() => setConfirmPrune(true)} title="어떤 컨테이너도 쓰지 않는 익명 볼륨만 지웁니다. 이름 있는 볼륨은 지우지 않습니다.">
                쓰이지 않는 익명 볼륨 정리{strayCount > 0 ? ` (${strayCount})` : ""}
              </button>
            </section>

            <section className="card overflow-hidden">
              <div className="overflow-x-auto">
                <div role="table" aria-label="볼륨 목록" style={{ minWidth: 700 }}>
                  <div role="row" className="row hd" style={{ gridTemplateColumns: COLS }}>
                    {["이름", "드라이버", "사용 컨테이너", "생성", ""].map((h, i) => <div key={i} role="columnheader" aria-label={h || "작업"}>{h}</div>)}
                  </div>
                  {shown.map((v) => (
                    <div role="row" key={v.name} className="row" style={{ gridTemplateColumns: COLS }}>
                      <div role="cell" className="flex min-w-0 items-center gap-2">
                        <span className={`truncate font-medium ${v.anonymous ? "mono" : ""}`} title={v.name}>{label(v)}</span>
                        {v.anonymous && <Badge tone="mute">익명</Badge>}
                      </div>
                      <div role="cell" className="mono" style={{ color: "var(--muted)" }}>{v.driver}</div>
                      <div role="cell" className="truncate" title={v.used_by.join(", ")} style={{ color: v.used_by.length ? "var(--fg2)" : "var(--subtle)" }}>
                        {v.used_by.length ? v.used_by.join(", ") : "미사용"}
                      </div>
                      <div role="cell" style={{ color: "var(--muted)" }}>{v.created}</div>
                      <div role="cell">
                        <button className="icon-btn" aria-label={`볼륨 ${label(v)} 삭제`} title="삭제" disabled={busy} onClick={() => setPending(v)}>
                          <Trash2 size={15} strokeWidth={2} />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
              {volumes.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>
                  {loading ? "목록을 불러오는 중입니다…" : "볼륨이 없습니다. 컨테이너를 만들 때 -v 이름:/경로 로 지정하면 생깁니다."}
                </div>
              )}
              {volumes.length > 0 && shown.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>'{query}'와 일치하는 볼륨이 없습니다</div>
              )}
              <div className="border-t px-4 py-2.5 text-xs" style={{ borderColor: "var(--line)", color: "var(--subtle)" }}>
                {shown.length}개 표시 · 전체 {volumes.length}개
              </div>
            </section>
          </>
        )}
      </main>
      {pending && (
        <ConfirmDialog title="볼륨 삭제" confirmLabel="삭제" busy={busy} onConfirm={() => void remove()} onCancel={() => setPending(null)}>
          볼륨 <b className="mono">{label(pending)}</b>을(를) 삭제합니다. <b>안의 데이터가 모두 사라지며 되돌릴 수 없습니다.</b>{" "}
          {pending.used_by.length > 0 ? "쓰는 컨테이너가 있으면 삭제되지 않고 이유를 알려 드립니다." : ""}
        </ConfirmDialog>
      )}
      {confirmPrune && (
        <ConfirmDialog title="익명 볼륨 정리" confirmLabel="정리" busy={busy} onConfirm={() => void prune()} onCancel={() => setConfirmPrune(false)}>
          어떤 컨테이너(중지된 것 포함)도 쓰지 않는 <b>익명 볼륨</b>을 모두 지웁니다. 이름 있는 볼륨은 지우지 않습니다. 안의 데이터는 되돌릴 수 없습니다.
        </ConfirmDialog>
      )}
    </>
  );
}

/** 익명 볼륨은 64자리 ID가 길어서 앞 12자리만 보인다. */
function label(v: VolumeRow): string {
  return v.anonymous ? v.name.slice(0, 12) : v.name;
}
