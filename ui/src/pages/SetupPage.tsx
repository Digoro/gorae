import { AlertTriangle } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { DriveChoice, driveNote, tooSmall } from "../components/DriveChoice";
import { Logo } from "../components/Logo";
import { Alert } from "../components/ui";
import { driveOf, errorText, formatSize, samePath } from "../format";
import { useStore } from "../store";
import type { Drive } from "../types";

// 첫 실행: 엔진 데이터(배포판)를 둘 위치를 고른다. 시안 Installer.dc.html의 문구를 따른다.
export function SetupPage() {
  const { finishSetup } = useStore();
  const [drives, setDrives] = useState<Drive[]>([]);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [integration, setIntegration] = useState(true);

  useEffect(() => {
    api.listDrives().then((d) => {
      setDrives(d);
      // 기본은 시스템 드라이브(시안과 같다). 경고가 함께 보인다.
      const def = d.find((x) => x.system) ?? d[0];
      if (def) setPath(def.path);
    }).catch((e) => setError(errorText(e)));
  }, []);

  const current = driveOf(path, drives);
  const browse = async () => {
    const p = await api.pickFolder().catch(() => null);
    if (p) setPath(p);
  };
  const install = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.setupInstall(path, integration);
      finishSetup();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  return (
    <div className="mx-auto flex min-h-full w-full max-w-[640px] flex-col justify-center gap-[22px] p-8">
      <div className="flex items-center gap-3">
        <Logo size={36} />
        <div>
          <div className="text-xl font-semibold">Gorae 설치</div>
          <div className="text-[13px]" style={{ color: "var(--muted)" }}>Docker 엔진 매니저 · 엔진이 저장될 위치를 선택하세요</div>
        </div>
      </div>

      <section className="card flex flex-col gap-3.5 p-[18px]">
        <div role="radiogroup" aria-label="데이터 저장 위치" className="flex flex-col gap-2.5">
          {drives.map((d) => (
            <DriveChoice key={d.letter} role="radio" disabled={tooSmall(d)} drive={d} note={driveNote(d)} selected={samePath(path, d.path)} onSelect={() => setPath(d.path)} />
          ))}
        </div>
        <div className="flex gap-2">
          <input
            aria-label="저장 위치 경로"
            value={path}
            readOnly
            className="mono min-w-0 flex-1 rounded-lg border px-3 py-[9px]"
            style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--fg)" }}
          />
          <button className="btn" onClick={() => void browse()} disabled={busy}>찾아보기…</button>
        </div>
        {current?.system ? (
          <div role="status" className="flex items-start gap-2.5 rounded-lg px-3 py-2.5 text-[13px]" style={{ background: "var(--warn-bg)", color: "var(--warn)" }}>
            <AlertTriangle size={16} className="mt-0.5 shrink-0" aria-hidden="true" />
            <span>{current.letter} 드라이브 여유 공간이 {formatSize(current.free)}입니다. 이미지가 쌓이면 빠르게 줄어드니 다른 드라이브를 권장합니다.</span>
          </div>
        ) : current ? (
          <Alert tone="ok">여유 공간이 충분합니다.</Alert>
        ) : null}
        <label className="flex items-start gap-2.5 text-[13px]">
          <input type="checkbox" checked={integration} onChange={(e) => setIntegration(e.target.checked)} disabled={busy} className="mt-1" />
          <span>
            터미널에서 docker 명령 사용 (권장)
            <span className="hint block">사용자 환경 변수 DOCKER_HOST와 PATH, docker context를 설정합니다. 설정에서 언제든 끌 수 있습니다.</span>
          </span>
        </label>
        {error && <Alert tone="bad">{error}</Alert>}
        <div className="text-xs leading-relaxed" style={{ color: "var(--subtle)" }}>
          엔진 데이터는 선택한 위치에 <span className="mono">ext4.vhdx</span> 한 파일로 저장됩니다. 설치 후에도 설정에서 위치를 옮길 수 있고,
          지운 이미지의 공간은 설정의 &lsquo;디스크 정리&rsquo;로 돌려받을 수 있습니다. 비어 있거나 아직 없는 폴더를 고르세요.
        </div>
      </section>

      <div className="flex justify-end gap-2.5">
        <button className="btn" onClick={() => void api.quitApp()} disabled={busy}>취소</button>
        <button className="btn btn-primary px-5" onClick={() => void install()} disabled={busy || !path} style={{ opacity: busy || !path ? 0.6 : 1 }}>
          {busy ? "설치 중…" : "설치"}
        </button>
      </div>
    </div>
  );
}
