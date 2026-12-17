import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, openLogs, openStats } from "../api";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { EnginePanel } from "../components/EnginePanel";
import { Header } from "../components/Header";
import { Alert, Badge, Dot, Spinner, toneOf } from "../components/ui";
import { errorText, formatPercent, formatSize } from "../format";
import { useStore } from "../store";
import type { ContainerDetail, LogLevel, LogLine, StatsView } from "../types";

type Tab = "overview" | "logs" | "env";
type Acting = "starting" | "stopping" | "restarting" | null;

const MAX_LOG_LINES = 2000;
const LOG_COLOR: Record<LogLevel, string> = {
  normal: "var(--fg2)", muted: "var(--muted)", warn: "var(--warn)", error: "var(--bad)",
};

export function DetailPage({ id }: { id: string }) {
  const { engine, go, revision } = useStore();
  const running = engine.kind === "running";
  const [detail, setDetail] = useState<ContainerDetail | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [acting, setActing] = useState<Acting>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("overview");
  const [reveal, setReveal] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [cmdCopied, setCmdCopied] = useState(false);

  const load = useCallback(async () => {
    try {
      setDetail(await api.inspect(id));
      setLoadError(null);
    } catch (e) {
      setLoadError(errorText(e));
    }
  }, [id]);

  // 처음, 그리고 컨테이너가 바뀌었다는 알림이 올 때마다 다시 읽는다.
  useEffect(() => {
    if (running) void load();
  }, [running, load, revision]);

  const act = async (action: "start" | "stop" | "restart") => {
    setActionError(null);
    setActing(action === "start" ? "starting" : action === "stop" ? "stopping" : "restarting");
    try {
      await api.containerAction(id, action);
    } catch (e) {
      setActionError(errorText(e));
    } finally {
      setActing(null);
      await load();
    }
  };

  const doDelete = async () => {
    if (!detail) return;
    setDeleting(true);
    setActionError(null);
    try {
      await api.containerRemove(id, detail.state.kind === "running");
      go({ name: "containers" });
    } catch (e) {
      setConfirmDelete(false);
      setActionError(errorText(e));
    } finally {
      setDeleting(false);
    }
  };

  const copyRunCommand = async () => {
    if (!detail) return;
    try {
      await navigator.clipboard.writeText(detail.run_command);
      setCmdCopied(true);
      window.setTimeout(() => setCmdCopied(false), 1500);
    } catch {
      setActionError("클립보드에 복사하지 못했습니다. 아래 명령을 직접 선택해서 복사하세요:\n" + detail.run_command);
    }
  };

  const state = detail?.state;
  const isRunning = state?.kind === "running";
  const view = acting === "restarting" ? { tone: "warn" as const, label: "재시작 중…" } : state ? { tone: toneOf(state.kind), label: state.label } : null;

  const title = (
    <nav aria-label="경로" className="flex items-center gap-2">
      <button className="link" style={{ color: "var(--muted)", textDecoration: "none" }} onClick={() => go({ name: "containers" })}>컨테이너</button>
      <span style={{ color: "var(--subtle)" }}>/</span>
      <span className="font-semibold">{detail?.name ?? "…"}</span>
    </nav>
  );

  return (
    <>
      <Header title={title} />
      <main className={`flex flex-col gap-5 p-6 ${tab === "logs" && detail ? "min-h-0 flex-1" : ""}`}>
        {!running ? (
          <EnginePanel />
        ) : !detail ? (
          <div className="flex flex-col items-center justify-center gap-3 py-24" role="status">
            {!loadError && <Spinner size={30} color="var(--accent)" />}
            <div style={{ color: "var(--muted)" }}>{loadError ? `컨테이너를 읽지 못했습니다: ${loadError}` : "컨테이너 정보를 불러오는 중입니다…"}</div>
            {loadError && <button className="btn" onClick={() => go({ name: "containers" })}>목록으로</button>}
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-3.5">
              <div className="flex min-w-0 flex-[1_1_320px] flex-wrap items-center gap-3">
                {view && <Dot tone={view.tone} size={12} />}
                <h1 className="m-0 text-[22px] font-semibold">{detail.name}</h1>
                {view && <Badge tone={view.tone}>{view.label}</Badge>}
                <span className="mono" style={{ color: "var(--muted)" }}>{detail.short_id}</span>
              </div>
              <div className="flex gap-2">
                <button className="btn" onClick={() => void copyRunCommand()} title="같은 컨테이너를 다시 만드는 docker run 명령을 복사합니다">{cmdCopied ? "복사했습니다" : "run 명령 복사"}</button>
                <button className="btn" onClick={() => void act("restart")} disabled={!isRunning || acting !== null} style={{ opacity: !isRunning || acting ? 0.5 : 1 }}>재시작</button>
                {isRunning || acting === "restarting" ? (
                  <button className="btn !font-semibold" onClick={() => void act("stop")} disabled={acting !== null} style={{ opacity: acting ? 0.6 : 1 }}>{acting === "stopping" ? "중지하는 중…" : "중지"}</button>
                ) : (
                  <button className="btn btn-primary" onClick={() => void act("start")} disabled={acting !== null} style={{ opacity: acting ? 0.6 : 1 }}>{acting === "starting" ? "시작하는 중…" : "시작"}</button>
                )}
                <button className="btn" onClick={() => setConfirmDelete(true)} disabled={acting !== null} style={{ color: "var(--bad)", opacity: acting ? 0.5 : 1 }}>삭제</button>
              </div>
            </div>
            {actionError && <div role="alert" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: "var(--bad)", background: "var(--bad-bg)", whiteSpace: "pre-wrap" }}>{actionError}</div>}

            <div role="tablist" aria-label="상세 탭" className="flex gap-1 border-b" style={{ borderColor: "var(--line)" }}>
              {([["overview", "개요"], ["logs", "로그"], ["env", "환경 변수"]] as const).map(([k, label]) => (
                <button
                  key={k}
                  role="tab"
                  aria-selected={tab === k}
                  onClick={() => setTab(k)}
                  className="-mb-px border-0 border-b-2 bg-transparent px-3.5 py-2.5 text-sm font-medium"
                  style={{ borderBottomColor: tab === k ? "var(--accent)" : "transparent", color: tab === k ? "var(--fg)" : "var(--muted)" }}
                >
                  {label}
                </button>
              ))}
            </div>

            {tab === "overview" && <Overview detail={detail} running={isRunning} />}
            {tab === "logs" && <Logs id={id} isRunning={isRunning} restarting={acting === "restarting"} />}
            {tab === "env" && (
              <section className="card px-[18px] pb-2 pt-1.5">
                <div className="my-2.5 flex flex-wrap items-center justify-between gap-2">
                  <h2 className="m-0 text-sm font-semibold">환경 변수 {detail.env.length}개</h2>
                  <button className="btn !px-3 !py-1.5 !text-[13px]" onClick={() => setReveal((r) => !r)}>{reveal ? "값 숨기기" : "비밀 값 표시"}</button>
                </div>
                {detail.env.map((e, i) => (
                  <div className="kv" key={`${e.key}-${i}`}>
                    <span className="mono font-semibold">{e.key}</span>
                    <span className="mono break-all text-right" style={{ color: "var(--fg2)" }}>{e.secret && !reveal ? "••••••••••••" : e.value}</span>
                  </div>
                ))}
                {detail.env.length === 0 && <div className="py-3" style={{ color: "var(--muted)" }}>설정된 환경 변수가 없습니다</div>}
                <div className="pb-1 pt-2.5 text-xs" style={{ color: "var(--subtle)" }}>이름에 SECRET, PASSWORD, TOKEN이 들어간 값은 기본으로 가려서 표시합니다.</div>
              </section>
            )}
          </>
        )}
      </main>
      {confirmDelete && detail && (
        <ConfirmDialog
          title="컨테이너 삭제"
          confirmLabel={isRunning ? "정지하고 삭제" : "삭제"}
          busy={deleting}
          onConfirm={() => void doDelete()}
          onCancel={() => setConfirmDelete(false)}
        >
          <b>{detail.name}</b> 컨테이너를 삭제합니다.{isRunning && " 실행 중이라서 먼저 정지합니다."} 컨테이너 안에만 있던 데이터는 사라지고, 이름 있는 볼륨과 이미지는 남습니다.
        </ConfirmDialog>
      )}
    </>
  );
}

function Overview({ detail, running }: { detail: ContainerDetail; running: boolean }) {
  const [stats, setStats] = useState<StatsView | null>(null);

  // 실행 중일 때만 사용량 스트림을 연다.
  useEffect(() => {
    if (!running) {
      setStats(null);
      return;
    }
    let closed = false;
    let close: (() => void) | undefined;
    openStats(detail.id, (e) => {
      if (closed) return;
      if (e.stats) setStats(e.stats);
      if (e.ended) setStats(null);
    })
      .then((c) => (closed ? c() : (close = c)))
      .catch(() => {});
    return () => {
      closed = true;
      close?.();
    };
  }, [detail.id, running]);

  const mem = stats && stats.mem_limit > 0 ? Math.min(100, (stats.mem_bytes / stats.mem_limit) * 100) : 0;
  return (
    <>
      <div className="flex flex-wrap gap-4">
        <Metric label="CPU" value={stats ? formatPercent(stats.cpu_percent) : "—"} bar={stats ? Math.min(100, stats.cpu_percent) : 0} />
        <Metric label="메모리" value={stats ? formatSize(stats.mem_bytes) : "—"} bar={mem} />
        <Metric label="네트워크 수신 / 송신" value={stats ? `${formatSize(stats.net_rx)} / ${formatSize(stats.net_tx)}` : "—"} />
        <Metric label="재시작 횟수" value={String(detail.restart_count)} />
      </div>
      <div className="flex flex-wrap gap-4">
        <Card title="기본 정보">
          <Kv k="이미지" mono v={detail.image} />
          <Kv k="명령어" mono v={detail.command || "—"} />
          <Kv k="재시작 정책" mono v={detail.restart_policy} />
          <Kv k="생성 시각" v={detail.created_at} />
        </Card>
        <Card title="네트워크와 포트">
          <Kv k="네트워크" mono v={detail.network || "—"} />
          <Kv k="IP 주소" mono v={detail.ip || "—"} />
          {detail.ports.length === 0 ? <Kv k="포트" v="게시된 포트 없음" /> : detail.ports.map((p) => <Kv key={p.text} k="포트" mono v={p.text} />)}
        </Card>
      </div>
      <Card title="마운트" wide>
        {detail.mounts.length === 0 && <div className="py-3" style={{ color: "var(--muted)" }}>마운트가 없습니다</div>}
        {detail.mounts.map((m) => (
          <div className="kv" key={`${m.source}-${m.destination}`}>
            <span className="flex flex-wrap items-center gap-2.5">
              <span className="rounded-md px-2 py-0.5 text-xs" style={{ background: "var(--tag)", color: "var(--fg2)" }}>{m.kind}</span>
              <span className="mono break-all">{m.source}</span>
              <span style={{ color: "var(--subtle)" }}>→</span>
              <span className="mono break-all">{m.destination}</span>
            </span>
            <span className="text-xs" style={{ color: m.read_only ? "var(--warn)" : "var(--muted)" }}>{m.read_only ? "읽기 전용" : "읽기/쓰기"}</span>
          </div>
        ))}
      </Card>
    </>
  );
}

function Metric({ label, value, bar }: { label: string; value: string; bar?: number }) {
  return (
    <div className="card min-w-[170px] flex-1 p-4">
      <div className="text-[13px]" style={{ color: "var(--muted)" }}>{label}</div>
      <div className="mt-0.5 text-2xl font-semibold">{value}</div>
      {bar !== undefined && (
        <div className="mt-2.5 h-1 rounded-sm" style={{ background: "var(--line)" }}>
          <div className="h-1 rounded-sm" style={{ width: `${Math.max(bar, bar > 0 ? 1 : 0)}%`, background: "var(--accent)" }} />
        </div>
      )}
    </div>
  );
}

function Card({ title, children, wide }: { title: string; children: ReactNode; wide?: boolean }) {
  return (
    <section className={`card min-w-0 px-[18px] pb-2 pt-1.5 ${wide ? "" : "flex-[1_1_340px]"}`}>
      <h2 className="mb-1 mt-3 text-sm font-semibold">{title}</h2>
      {children}
    </section>
  );
}

function Kv({ k, v, mono }: { k: string; v: string; mono?: boolean }) {
  return (
    <div className="kv">
      <span className="k">{k}</span>
      <span className={`break-all text-right ${mono ? "mono" : ""}`}>{v}</span>
    </div>
  );
}

function Logs({ id, isRunning, restarting }: { id: string; isRunning: boolean; restarting: boolean }) {
  const [lines, setLines] = useState<LogLine[]>([]);
  const [live, setLive] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [epoch, setEpoch] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const runningRef = useRef(isRunning);
  runningRef.current = isRunning;

  // 로그 스트림. 컨테이너가 다시 시작되면(실행 상태가 바뀌거나 스트림이 끊기면) 처음부터 다시 연다.
  useEffect(() => {
    let closed = false;
    let close: (() => void) | undefined;
    let retry: number | undefined;
    setLines([]);
    setError(null);
    setLive(true);
    openLogs(id, 200, (e) => {
      if (closed) return;
      if (e.lines.length) setLines((prev) => [...prev, ...e.lines].slice(-MAX_LOG_LINES));
      if (e.error) setError(e.error);
      if (e.ended) {
        setLive(false);
        // 컨테이너가 아직 실행 중이면(재시작 등) 잠시 뒤 다시 연다.
        if (runningRef.current) retry = window.setTimeout(() => setEpoch((n) => n + 1), 1000);
      }
    })
      .then((c) => (closed ? c() : (close = c)))
      .catch((e) => {
        if (!closed) {
          setError(errorText(e));
          setLive(false);
        }
      });
    return () => {
      closed = true;
      close?.();
      window.clearTimeout(retry);
    };
  }, [id, isRunning, epoch]);

  // 맨 아래를 보고 있으면 새 줄을 따라간다.
  useLayoutEffect(() => {
    const el = box.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  const liveTone = live && isRunning ? "var(--ok)" : restarting ? "var(--warn)" : "var(--muted)";
  const liveLabel = live && isRunning ? "실시간 수신 중" : restarting ? "재연결 중…" : "컨테이너가 중지됨";
  return (
    <section className="card flex min-h-[240px] flex-1 flex-col overflow-hidden">
      <div className="flex flex-wrap justify-between gap-2 border-b px-4 py-3 text-[13px]" style={{ borderColor: "var(--line)" }}>
        <span className="font-semibold">로그</span>
        <span className="inline-flex items-center gap-1.5" style={{ color: liveTone }}>
          <span className={`h-1.5 w-1.5 rounded-full ${live && isRunning ? "pulse" : ""}`} style={{ background: liveTone }} />
          {liveLabel}
        </span>
      </div>
      {error && <div className="px-4 pt-3"><Alert tone="bad">{error}</Alert></div>}
      <div
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
        }}
        className="flex min-h-0 flex-1 flex-col gap-[3px] overflow-auto px-4 py-3.5"
        style={{ background: "var(--bg)" }}
        tabIndex={0}
        aria-label="컨테이너 로그"
      >
        {lines.length === 0 && <div style={{ color: "var(--muted)" }}>표시할 로그가 없습니다</div>}
        {lines.map((l, i) => (
          <div key={i} className="flex gap-3.5">
            <span className="mono shrink-0" style={{ color: "var(--subtle)" }}>{l.time}</span>
            <span className="mono break-all" style={{ color: LOG_COLOR[l.level] }}>{l.text}</span>
          </div>
        ))}
      </div>
    </section>
  );
}