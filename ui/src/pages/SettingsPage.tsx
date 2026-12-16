import { AlertTriangle, Loader2 } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import { DriveChoice, driveNote, tooSmall } from "../components/DriveChoice";
import { Header, PageTitle, enginePill } from "../components/Header";
import { IntegrationSection } from "../components/IntegrationSection";
import { NetworkSection } from "../components/NetworkSection";
import { Section } from "../components/Section";
import { Switch } from "../components/Switch";
import { Alert, Pill } from "../components/ui";
import { driveOf, errorText, formatSize, samePath } from "../format";
import { useStore, type Theme } from "../store";
import type { CleanResult, Drive, Settings } from "../types";

// 시안(Settings.dc.html) 구성. 시안과 다른 곳:
// - "삭제한 공간 자동 회수" 스위치 대신 "디스크 정리" 버튼(스파스 VHD는 공간을 돌려주지 않음, docs/rootfs.md).
// - "Docker 연동"(6단계)과 사내망(프록시·CA) 섹션은 components/ 에 있다. 네트워크 섹션은 시안에 없는 추가 화면이다.
export function SettingsPage() {
  const { engine, engineBusy, theme, setTheme, restartEngine, overview } = useStore();
  const pill = enginePill(engine.kind, engine.progress);
  const running = engine.kind === "running";

  const [s, setS] = useState<Settings | null>(null);
  const [drives, setDrives] = useState<Drive[]>([]);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.getSettings().then(setS).catch((e) => setError(errorText(e)));
    api.listDrives().then(setDrives).catch(() => {});
  }, []);
  // 엔진 상태가 바뀔 때마다 다시 읽는다(VHD 크기, 이동 뒤 위치).
  useEffect(load, [load, engine.kind]);

  const toggle = (key: "autostart" | "tray_on_close", set: (on: boolean) => Promise<void>) => (on: boolean) => {
    setError(null);
    set(on).then(() => setS((cur) => (cur ? { ...cur, [key]: on } : cur))).catch((e) => setError(errorText(e)));
  };

  // 위치 이동
  const [picking, setPicking] = useState(false);
  const [target, setTarget] = useState("");
  const [moving, setMoving] = useState(false);
  const [moved, setMoved] = useState(false);
  const startPick = () => {
    setMoved(false);
    setError(null);
    const cur = s?.data_dir ?? "";
    setTarget(drives.find((d) => !samePath(d.path, cur) && !tooSmall(d))?.path ?? "");
    setPicking(true);
  };
  const browse = async () => {
    const p = await api.pickFolder().catch(() => null);
    if (p) setTarget(p);
  };
  const doMove = async () => {
    setMoving(true);
    setPicking(false);
    setError(null);
    try {
      await api.moveData(target);
      setMoved(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setMoving(false);
      load();
    }
  };

  // 디스크 정리
  const [cleaning, setCleaning] = useState(false);
  const [cleaned, setCleaned] = useState<CleanResult | null>(null);
  const doClean = async () => {
    setCleaning(true);
    setCleaned(null);
    setError(null);
    try {
      setCleaned(await api.cleanDisk());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setCleaning(false);
      load();
    }
  };

  // 배포판 초기화(2단계 확인)
  const [resetStep, setResetStep] = useState<0 | 1>(0);
  const [resetting, setResetting] = useState(false);
  const doReset = async () => {
    setResetting(true);
    setResetStep(0);
    setError(null);
    try {
      await api.resetEngine();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setResetting(false);
      load();
    }
  };

  const busy = engineBusy || moving || cleaning || resetting;
  const curDrive = s ? driveOf(s.data_dir, drives) : undefined;
  const targetDrive = driveOf(target, drives);

  return (
    <>
      <Header title={<PageTitle>설정</PageTitle>} />
      <main className="flex max-w-[860px] flex-col gap-6 p-6">
        {error && <Alert tone="bad">{error}</Alert>}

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
          <div className="kv">
            <span><div>로그인할 때 Gorae 시작</div><div className="hint">Windows에 로그인하면 트레이에서 자동으로 실행합니다</div></span>
            <Switch on={s?.autostart ?? false} label="로그인할 때 Gorae 시작" disabled={!s} onChange={toggle("autostart", api.setAutostart)} />
          </div>
          <div className="kv">
            <span><div>창을 닫으면 트레이에서 계속 실행</div><div className="hint">끄면 창을 닫을 때 엔진도 함께 종료합니다</div></span>
            <Switch on={s?.tray_on_close ?? true} label="창을 닫으면 트레이에서 계속 실행" disabled={!s} onChange={toggle("tray_on_close", api.setTrayOnClose)} />
          </div>
        </Section>

        <Section title="엔진">
          <div className="kv"><span className="k">상태</span><Pill tone={pill.tone}>{pill.label}</Pill></div>
          <div className="kv"><span className="k">접속 주소</span><span className="mono">127.0.0.1:{engine.port}</span></div>
          <div className="kv items-start">
            <span><div>배포판 위치</div><div className="hint">이미지·컨테이너 데이터가 저장되는 곳{s?.data_size != null && ` · 현재 ${formatSize(s.data_size)}`}</div></span>
            <span className="flex min-w-0 flex-col items-end gap-2">
              <span className="mono break-all text-right">{s?.data_dir ?? "…"}</span>
              {!picking && (
                <button className="btn" style={{ padding: "6px 12px", fontSize: 13, opacity: busy ? 0.6 : 1 }} onClick={startPick} disabled={busy || !s}>
                  위치 변경…
                </button>
              )}
            </span>
          </div>

          {s?.data_on_system_drive && curDrive && !picking && !moving && (
            <div className="mb-2.5 mt-1">
              <Warn>
                {curDrive.letter} 드라이브 여유 공간이 {formatSize(curDrive.free)}입니다. 이미지가 쌓이면 빠르게 줄어드니 다른 드라이브로 옮기는 것을 권장합니다.
              </Warn>
            </div>
          )}

          {picking && (
            <div className="mb-3 mt-1 flex flex-col gap-2.5 rounded-[10px] border p-3.5" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
              <div className="text-[13px] font-semibold">새 위치 선택</div>
              {drives.map((d) => (
                <DriveChoice
                  key={d.letter}
                  role="button"
                  drive={d}
                  note={samePath(d.path, s?.data_dir ?? "") ? "지금 위치" : driveNote(d)}
                  disabled={samePath(d.path, s?.data_dir ?? "") || tooSmall(d)}
                  selected={samePath(d.path, target)}
                  onSelect={() => setTarget(d.path)}
                />
              ))}
              <div className="flex gap-2">
                <input aria-label="새 위치 경로" value={target} readOnly className="mono min-w-0 flex-1 rounded-lg border px-3 py-2" style={{ borderColor: "var(--line)", background: "var(--surface)", color: "var(--fg)" }} />
                <button className="btn" onClick={() => void browse()}>찾아보기…</button>
              </div>
              {targetDrive?.system && (
                <Warn>{targetDrive.letter} 드라이브는 Windows가 설치된 드라이브입니다. 여유 공간 {formatSize(targetDrive.free)}.</Warn>
              )}
              <div className="hint">엔진이 잠시 중지되고, 데이터 크기에 따라 몇 분 걸릴 수 있습니다. 기존 데이터는 그대로 옮겨집니다. 비어 있거나 아직 없는 폴더만 고를 수 있습니다.</div>
              <div className="flex justify-end gap-2">
                <button className="btn" onClick={() => setPicking(false)}>취소</button>
                <button className="btn btn-primary" onClick={() => void doMove()} disabled={!target} style={{ opacity: target ? 1 : 0.6 }}>이 위치로 이동</button>
              </div>
            </div>
          )}
          {moving && (
            <div role="status" className="mb-3 mt-1 flex items-center gap-2.5 rounded-lg p-3 text-[13px]" style={{ background: "var(--warn-bg)", color: "var(--warn)" }}>
              <Loader2 size={16} className="animate-spin" aria-hidden="true" />
              데이터를 옮기는 중입니다. 엔진이 중지되어 있으며 끝나면 자동으로 다시 시작합니다.
            </div>
          )}
          {moved && !moving && <div className="mb-3 mt-1"><Alert tone="ok">이동을 마쳤습니다. 엔진을 다시 시작했습니다.</Alert></div>}

          <div className="kv">
            <span>
              <div>디스크 정리</div>
              <div className="hint">지운 이미지가 차지하던 공간을 Windows에 돌려줍니다. 엔진이 잠시 중지됩니다.</div>
              {cleaned && (
                <div className="hint mt-1" style={{ color: "var(--ok)" }} role="status">
                  {cleaned.after < cleaned.before ? `${formatSize(cleaned.before)} → ${formatSize(cleaned.after)} (${formatSize(cleaned.before - cleaned.after)} 확보)` : `${formatSize(cleaned.after)} — 돌려받을 공간이 없었습니다`}
                </div>
              )}
            </span>
            <button className="btn" onClick={() => void doClean()} disabled={busy || !s?.data_size} style={{ opacity: busy || !s?.data_size ? 0.6 : 1 }}>
              {cleaning ? "정리 중…" : "정리"}
            </button>
          </div>
          <div className="kv">
            <span><div>엔진 재시작</div><div className="hint">실행 중인 컨테이너는 정책에 따라 다시 시작됩니다</div></span>
            <button className="btn" onClick={() => void restartEngine()} disabled={busy} style={{ opacity: busy ? 0.6 : 1 }}>
              {engineBusy ? (engine.kind === "starting" || engine.kind === "stopping" ? "재시작 중…" : "처리 중…") : "재시작"}
            </button>
          </div>
        </Section>

        <IntegrationSection onError={setError} />
        <NetworkSection onError={setError} />

        <Section title="정보">
          <div className="kv"><span className="k">Gorae 버전</span><span className="mono">{s?.app_version ?? overview?.app_version ?? "—"}</span></div>
          <div className="kv"><span className="k">만든 사람</span><span style={{ color: "var(--muted)" }}>이상훈 (digoro)</span></div>
          <div className="kv"><span className="k">Docker Engine</span><span className="mono">{running && overview?.engine_version ? overview.engine_version : "—"}</span></div>
          <div className="kv">
            <span><div>로그 폴더</div><div className="hint mono break-all">{overview?.log_dir ?? "%LOCALAPPDATA%\\gorae\\logs"}</div></span>
            <button className="btn" style={{ padding: "6px 12px", fontSize: 13 }} onClick={() => void api.openLogDir().catch((e) => setError(errorText(e)))}>폴더 열기</button>
          </div>
          <DiagnosticsRow onError={setError} />
        </Section>

        <Section title="위험 영역">
          <div className="kv">
            <span>
              <div>배포판 초기화</div>
              <div className="hint">엔진 배포판을 지우고 새로 만듭니다. 이미지, 컨테이너, 볼륨이 모두 사라지며 되돌릴 수 없습니다.</div>
            </span>
            {resetStep === 0 ? (
              <button className="btn" onClick={() => setResetStep(1)} disabled={busy} style={{ color: "var(--bad)", borderColor: "var(--bad)", opacity: busy ? 0.6 : 1 }}>
                {resetting ? "초기화 중…" : "초기화…"}
              </button>
            ) : (
              <span className="flex gap-2" role="alertdialog" aria-label="배포판 초기화 확인">
                <button className="btn" onClick={() => setResetStep(0)}>취소</button>
                <button className="btn" onClick={() => void doReset()} style={{ background: "var(--bad)", borderColor: "var(--bad)", color: "#fff", fontWeight: 600 }}>
                  모든 데이터 삭제
                </button>
              </span>
            )}
          </div>
        </Section>
      </main>
    </>
  );
}

/** 문제를 알릴 때 붙여 넣을 진단 정보를 클립보드로 복사한다. 클립보드를 못 쓰면 텍스트 상자로 보여 준다. */
function DiagnosticsRow({ onError }: { onError: (m: string) => void }) {
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [text, setText] = useState<string | null>(null);

  const copy = async () => {
    setBusy(true);
    setCopied(false);
    setText(null);
    try {
      const t = await api.diagnostics();
      try {
        await navigator.clipboard.writeText(t);
        setCopied(true);
      } catch {
        setText(t);
      }
    } catch (e) {
      onError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="kv">
        <span>
          <div>진단 정보</div>
          <div className="hint">버전, WSL 상태, 엔진 상태, 최근 로그를 한 번에 복사합니다. 프록시 자격 증명과 Windows 사용자 이름은 가립니다.</div>
        </span>
        <button className="btn" style={{ padding: "6px 12px", fontSize: 13, opacity: busy ? 0.6 : 1 }} onClick={() => void copy()} disabled={busy}>
          {busy ? "모으는 중…" : copied ? "복사했습니다" : "복사"}
        </button>
      </div>
      {text !== null && (
        <textarea
          readOnly
          aria-label="진단 정보"
          className="mono"
          style={{ width: "100%", height: 180, fontSize: 12, background: "var(--inset)", color: "var(--fg)", border: "1px solid var(--line)", borderRadius: 8, padding: 8 }}
          value={text}
          onFocus={(e) => e.currentTarget.select()}
        />
      )}
    </>
  );
}

function Warn({ children }: { children: ReactNode }) {
  return (
    <div role="status" className="flex items-start gap-2.5 rounded-lg px-3 py-2.5 text-[13px]" style={{ background: "var(--warn-bg)", color: "var(--warn)" }}>
      <AlertTriangle size={16} className="mt-0.5 shrink-0" aria-hidden="true" />
      <span>{children}</span>
    </div>
  );
}
