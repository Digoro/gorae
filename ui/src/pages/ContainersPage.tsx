import { Check, ChevronDown, ChevronRight, Copy, Play, RotateCw, Square, Trash2 } from "lucide-react";
import { useMemo, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { EnginePanel } from "../components/EnginePanel";
import { Header, PageTitle } from "../components/Header";
import { Alert, Badge, Dot, toneOf } from "../components/ui";
import { errorText } from "../format";
import { useStore } from "../store";
import type { ContainerRow } from "../types";

const COLS = "minmax(150px,1.2fr) minmax(170px,1.4fr) 150px minmax(110px,0.8fr) 90px 190px";
const NO_PROJECT = "";

/** 확인이 필요한 삭제. 컨테이너 하나 또는 compose 프로젝트 전체. */
type Pending = { kind: "container"; id: string; name: string; running: boolean } | { kind: "project"; project: string; count: number };

export function ContainersPage() {
  const { engine, containers, images, query, loading, listError, go } = useStore();
  const [copied, setCopied] = useState("");
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [pending, setPending] = useState<Pending | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => containers.filter((c) => !q || `${c.name} ${c.image} ${c.project ?? ""} ${c.service ?? ""}`.toLowerCase().includes(q)),
    [containers, q],
  );
  const runCount = containers.filter((c) => c.state.kind === "running").length;

  // compose 프로젝트별 묶음(이름순). 프로젝트가 없는 컨테이너는 NO_PROJECT 묶음.
  const groups = useMemo(() => {
    const m = new Map<string, ContainerRow[]>();
    for (const c of shown) {
      const k = c.project ?? NO_PROJECT;
      m.set(k, [...(m.get(k) ?? []), c]);
    }
    const keys = [...m.keys()].sort((a, b) => (a === NO_PROJECT ? 1 : b === NO_PROJECT ? -1 : a.localeCompare(b)));
    return keys.map((k) => ({ project: k, rows: m.get(k)! }));
  }, [shown]);
  const hasProjects = groups.some((g) => g.project !== NO_PROJECT);

  const copy = (id: string, full: string) => {
    void navigator.clipboard?.writeText(full);
    setCopied(id);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopied(""), 1200);
  };

  const toggle = (project: string) =>
    setCollapsed((s) => {
      const n = new Set(s);
      if (n.has(project)) n.delete(project);
      else n.add(project);
      return n;
    });

  const run = async (key: string, f: () => Promise<void>) => {
    setBusyKey(key);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusyKey(null);
    }
  };

  const confirmRemove = async () => {
    const p = pending;
    if (!p) return;
    await run(p.kind === "container" ? p.id : `project:${p.project}`, async () => {
      if (p.kind === "container") await api.containerRemove(p.id, p.running);
      else await api.projectAction(p.project, "remove");
    });
    setPending(null);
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
            {error && <Alert tone="bad">{error}</Alert>}
            <div className="flex flex-wrap gap-4">
              <Stat label="실행 중" value={String(runCount)} color="var(--ok)" />
              <Stat label="중지됨" value={String(containers.length - runCount)} />
              <Stat label="이미지 사용량" value={images.total_label.split(" ")[0]} unit={images.total_label.split(" ")[1]} />
            </div>
            <section className="card overflow-hidden">
              <div className="overflow-x-auto">
                <div role="table" aria-label="컨테이너 목록" style={{ minWidth: 960 }}>
                  <div role="row" className="row hd" style={{ gridTemplateColumns: COLS }}>
                    {["이름", "이미지", "상태", "포트", "생성", "ID"].map((h) => <div key={h} role="columnheader">{h}</div>)}
                  </div>
                  {groups.map(({ project, rows }) => {
                    const isProject = project !== NO_PROJECT;
                    const open = !collapsed.has(project);
                    const running = rows.filter((c) => c.state.kind === "running").length;
                    const gKey = `project:${project}`;
                    return (
                      <div key={project || "__none"} role="rowgroup">
                        {(isProject || hasProjects) && (
                          <div role="row" className="row" style={{ gridTemplateColumns: "1fr auto", background: "var(--hov)", minHeight: 44 }}>
                            <div role="cell" className="flex items-center gap-2 font-semibold">
                              <button className="icon-btn" aria-expanded={open} aria-label={`${isProject ? project : "단독 컨테이너"} ${open ? "접기" : "펼치기"}`} onClick={() => toggle(project)}>
                                {open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
                              </button>
                              <span>{isProject ? project : "단독 컨테이너"}</span>
                              {isProject && <span className="text-xs font-normal" style={{ color: "var(--muted)" }}>compose · {running}/{rows.length} 실행 중</span>}
                            </div>
                            {isProject && (
                              <div role="cell" className="flex items-center gap-1.5">
                                <GroupBtn label="모두 시작" icon={<Play size={14} />} disabled={busyKey !== null || running === rows.length} onClick={() => void run(gKey, () => api.projectAction(project, "start"))} />
                                <GroupBtn label="모두 중지" icon={<Square size={13} />} disabled={busyKey !== null || running === 0} onClick={() => void run(gKey, () => api.projectAction(project, "stop"))} />
                                <GroupBtn label="모두 재시작" icon={<RotateCw size={14} />} disabled={busyKey !== null || running === 0} onClick={() => void run(gKey, () => api.projectAction(project, "restart"))} />
                                <GroupBtn label="프로젝트 삭제" icon={<Trash2 size={14} />} danger disabled={busyKey !== null} onClick={() => setPending({ kind: "project", project, count: rows.length })} />
                                {busyKey === gKey && <span className="text-xs" style={{ color: "var(--muted)" }}>처리 중…</span>}
                              </div>
                            )}
                          </div>
                        )}
                        {open && rows.map((c) => {
                          const tone = toneOf(c.state.kind);
                          const isRunning = c.state.kind === "running";
                          return (
                            <div role="row" key={c.id} className="row" style={{ gridTemplateColumns: COLS }}>
                              <div role="cell" className="flex items-center gap-2.5 font-medium" style={{ paddingLeft: isProject ? 22 : undefined }}>
                                <Dot tone={tone} />
                                <button className="link truncate" onClick={() => go({ name: "detail", id: c.id })} title={c.name}>{c.name}</button>
                                {c.service && c.service !== c.name && <span className="truncate text-xs font-normal" style={{ color: "var(--subtle)" }}>{c.service}</span>}
                              </div>
                              <div role="cell" className="mono truncate" style={{ color: "var(--fg2)" }} title={c.image}>{c.image}</div>
                              <div role="cell"><Badge tone={tone}>{c.state.label}</Badge></div>
                              <div role="cell" className="mono flex flex-wrap gap-x-2" style={{ color: "var(--fg2)" }}>
                                <PortCell row={c} onError={setError} />
                              </div>
                              <div role="cell" style={{ color: "var(--muted)" }}>{c.created}</div>
                              <div role="cell" className="flex items-center gap-2">
                                <span className="mono" style={{ color: "var(--muted)" }}>{c.short_id}</span>
                                <button className="icon-btn" aria-label="ID 복사" onClick={() => copy(c.id, c.id)}>
                                  {copied === c.id ? <Check size={15} color="var(--ok)" strokeWidth={2.2} /> : <Copy size={15} strokeWidth={2} />}
                                </button>
                                <button
                                  className="icon-btn"
                                  aria-label={`${c.name} 삭제`}
                                  title="삭제"
                                  disabled={busyKey !== null}
                                  onClick={() => setPending({ kind: "container", id: c.id, name: c.name, running: isRunning })}
                                >
                                  <Trash2 size={15} strokeWidth={2} />
                                </button>
                              </div>
                            </div>
                          );
                        })}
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
      {pending && (
        <ConfirmDialog
          title={pending.kind === "container" ? "컨테이너 삭제" : "프로젝트 삭제"}
          confirmLabel={pending.kind === "container" && pending.running ? "정지하고 삭제" : "삭제"}
          busy={busyKey !== null}
          onConfirm={() => void confirmRemove()}
          onCancel={() => setPending(null)}
        >
          {pending.kind === "container" ? (
            <>
              <b>{pending.name}</b> 컨테이너를 삭제합니다.{pending.running && " 실행 중이라서 먼저 정지합니다."} 컨테이너 안에만 있던 데이터는 사라지고, 이름 있는 볼륨과 이미지는 남습니다.
            </>
          ) : (
            <>
              <b>{pending.project}</b> 프로젝트의 컨테이너 {pending.count}개를 모두 삭제합니다(실행 중이면 정지). 이름 있는 볼륨과 이미지는 남습니다.
            </>
          )}
        </ConfirmDialog>
      )}
    </>
  );
}

/** 게시된 포트를 누르면 브라우저로 localhost:<포트>를 연다. 칩이 아닌 항목(UDP 등)은 글자만 보인다. */
function PortCell({ row, onError }: { row: ContainerRow; onError: (m: string) => void }) {
  if (row.ports === "—") return <>—</>;
  return (
    <>
      {row.ports.split(", ").map((token) => {
        const host = Number(token.split("→")[0]);
        const link = row.port_links.includes(host);
        return link ? (
          <button
            key={token}
            className="link"
            title={`브라우저에서 http://localhost:${host} 열기`}
            onClick={() => void api.openUrl(`http://localhost:${host}`).catch((e) => onError(errorText(e)))}
          >
            {token}
          </button>
        ) : (
          <span key={token}>{token}</span>
        );
      })}
    </>
  );
}

function GroupBtn({ label, icon, onClick, disabled, danger }: { label: string; icon: ReactNode; onClick: () => void; disabled?: boolean; danger?: boolean }) {
  return (
    <button
      className="btn inline-flex items-center gap-1.5"
      style={{ padding: "4px 10px", fontSize: 12, opacity: disabled ? 0.45 : 1, color: danger ? "var(--bad)" : undefined }}
      onClick={onClick}
      disabled={disabled}
      title={label}
      aria-label={label}
    >
      {icon}
      <span className="hidden sm:inline">{label.replace("프로젝트 ", "").replace("모두 ", "")}</span>
    </button>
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
