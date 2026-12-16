import { Download, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, openPull } from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { EnginePanel } from "../components/EnginePanel";
import { Header, PageTitle } from "../components/Header";
import { Alert, Badge } from "../components/ui";
import { errorText, formatSize } from "../format";
import { useStore } from "../store";
import type { ImageRow, PullEvent } from "../types";

const COLS = "minmax(120px,1fr) minmax(130px,1fr) 140px 90px 100px 100px 56px";

export function ImagesPage() {
  const { engine, images, query, loading, listError } = useStore();
  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => images.rows.filter((i) => !q || `${i.repo}:${i.tag}`.toLowerCase().includes(q)),
    [images.rows, q],
  );

  const [ref, setRef] = useState("");
  const [pull, setPull] = useState<PullEvent | null>(null);
  const [pulling, setPulling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pending, setPending] = useState<ImageRow | null>(null);
  const [busy, setBusy] = useState(false);
  const closePull = useRef<(() => void) | null>(null);
  useEffect(() => () => closePull.current?.(), []);

  const start = async () => {
    const r = ref.trim();
    if (!r || pulling) return;
    setError(null);
    setNotice(null);
    setPull({ percent: null, status: "준비 중", done: false, error: null });
    setPulling(true);
    try {
      closePull.current = await openPull(r, (e) => {
        setPull(e);
        if (e.done || e.error) {
          setPulling(false);
          closePull.current?.();
          closePull.current = null;
          if (e.error) setError(e.error);
          else {
            setNotice(`${r} 이미지를 받았습니다`);
            setRef("");
          }
        }
      });
    } catch (e) {
      setPulling(false);
      setPull(null);
      setError(errorText(e));
    }
  };

  const removeImage = async () => {
    const im = pending;
    if (!im) return;
    setBusy(true);
    setError(null);
    try {
      await api.imageRemove(imageRef(im));
      setPending(null);
    } catch (e) {
      setPending(null);
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const prune = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const freed = await api.imagesPrune();
      setNotice(freed > 0 ? `태그 없는 이미지를 정리했습니다 (${formatSize(freed)} 확보)` : "정리할 태그 없는 이미지가 없습니다");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const hasDangling = images.rows.some((i) => i.repo === "<none>");

  return (
    <>
      <Header title={<PageTitle>이미지</PageTitle>} search={engine.kind === "running"} />
      <main className="flex flex-col gap-5 p-6">
        {engine.kind !== "running" ? (
          <EnginePanel />
        ) : (
          <>
            {listError && <div role="alert" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: "var(--bad)", background: "var(--bad-bg)" }}>목록을 읽지 못했습니다: {listError}</div>}
            {error && <Alert tone="bad"><span style={{ whiteSpace: "pre-wrap" }}>{error}</span></Alert>}
            {notice && <Alert tone="ok">{notice}</Alert>}

            <section className="card flex flex-col gap-3 p-4" aria-label="이미지 받기">
              <form
                className="flex flex-wrap items-center gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  void start();
                }}
              >
                <label htmlFor="pull-ref" className="text-[13px] font-medium" style={{ color: "var(--muted)" }}>이미지 받기</label>
                <input
                  id="pull-ref"
                  className="mono min-w-[240px] flex-1 rounded-lg px-3 py-2 text-[13px]"
                  style={{ background: "var(--inset)", color: "var(--fg)", border: "1px solid var(--line)" }}
                  placeholder="nginx:latest, ghcr.io/org/app:1.0"
                  value={ref}
                  onChange={(e) => setRef(e.target.value)}
                  disabled={pulling}
                  autoComplete="off"
                  spellCheck={false}
                />
                <button type="submit" className="btn btn-primary inline-flex items-center gap-1.5" disabled={pulling || ref.trim() === ""} style={{ opacity: pulling || ref.trim() === "" ? 0.55 : 1 }}>
                  <Download size={15} aria-hidden="true" />
                  {pulling ? "받는 중…" : "받기"}
                </button>
                <button type="button" className="btn" onClick={() => void prune()} disabled={busy || pulling || !hasDangling} style={{ opacity: busy || pulling || !hasDangling ? 0.5 : 1 }} title="태그가 없는 이미지(<none>)를 모두 지웁니다">
                  태그 없는 이미지 정리
                </button>
              </form>
              {pull && pulling && (
                <div aria-live="polite">
                  <div className="mb-1 flex justify-between text-xs" style={{ color: "var(--muted)" }}>
                    <span>{pull.status}</span>
                    <span>{pull.percent != null ? `${Math.floor(pull.percent)}%` : ""}</span>
                  </div>
                  <div role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pull.percent != null ? Math.floor(pull.percent) : undefined} className="h-1.5 overflow-hidden rounded-full" style={{ background: "var(--mute-bg)" }}>
                    <div className="h-full rounded-full" style={{ width: `${pull.percent ?? 4}%`, background: "var(--accent)", transition: "width .15s" }} />
                  </div>
                </div>
              )}
            </section>

            <section className="card overflow-hidden">
              <div className="overflow-x-auto">
                <div role="table" aria-label="이미지 목록" style={{ minWidth: 800 }}>
                  <div role="row" className="row hd" style={{ gridTemplateColumns: COLS }}>
                    {["저장소", "태그", "이미지 ID", "크기", "생성", "사용", ""].map((h, i) => <div key={i} role="columnheader" aria-label={h || "작업"}>{h}</div>)}
                  </div>
                  {shown.map((im) => (
                    <div role="row" key={`${im.id}-${im.repo}:${im.tag}`} className="row" style={{ gridTemplateColumns: COLS }}>
                      <div role="cell" className="truncate font-medium" title={im.repo}>{im.repo}</div>
                      <div role="cell"><span className="mono rounded-md px-2 py-0.5" style={{ background: "var(--tag)", color: "var(--fg2)" }}>{im.tag}</span></div>
                      <div role="cell" className="mono" style={{ color: "var(--muted)" }}>{im.short_id}</div>
                      <div role="cell" className="mono" style={{ color: "var(--fg2)" }}>{im.size_label}</div>
                      <div role="cell" style={{ color: "var(--muted)" }}>{im.created}</div>
                      <div role="cell"><Badge tone={im.in_use ? "ok" : "mute"}>{im.in_use ? "사용 중" : "미사용"}</Badge></div>
                      <div role="cell">
                        <button className="icon-btn" aria-label={`${im.repo}:${im.tag} 삭제`} title="삭제" disabled={busy} onClick={() => setPending(im)}>
                          <Trash2 size={15} strokeWidth={2} />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
              {images.rows.length === 0 && (
                <div className="px-4 py-9 text-center" style={{ color: "var(--muted)" }}>
                  {loading ? "목록을 불러오는 중입니다…" : "이미지가 없습니다. 위에서 이름을 입력해 받으세요."}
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
      {pending && (
        <ConfirmDialog title="이미지 삭제" confirmLabel="삭제" busy={busy} onConfirm={() => void removeImage()} onCancel={() => setPending(null)}>
          <b className="mono">{imageRef(pending) === pending.id ? pending.short_id : `${pending.repo}:${pending.tag}`}</b> 이미지를 삭제합니다.{" "}
          {pending.in_use ? "이 이미지를 쓰는 컨테이너가 있으면 삭제되지 않고 이유를 알려 드립니다." : "다시 쓰려면 새로 받아야 합니다."}
        </ConfirmDialog>
      )}
    </>
  );
}

/** 삭제에 쓰는 이름: 태그가 있으면 `repo:tag`(그 태그만 제거), 없으면 이미지 ID. */
function imageRef(im: ImageRow): string {
  return im.tag === "<none>" || im.repo === "<none>" ? im.id : `${im.repo}:${im.tag}`;
}
