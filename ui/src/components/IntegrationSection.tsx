import { Check, Minus } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { errorText } from "../format";
import type { Integration } from "../types";
import { Section } from "./Section";
import { Switch } from "./Switch";
import { Alert } from "./ui";

// 터미널의 docker 명령이 Gorae 엔진을 쓰게 하는 설정(시안의 "Docker 연동"). 켜고 끌 수 있고, 끄면 이전 값으로 돌아간다.
export function IntegrationSection({ onError }: { onError: (m: string | null) => void }) {
  const [st, setSt] = useState<Integration | null>(null);
  const [busy, setBusy] = useState(false);
  const [changed, setChanged] = useState(false);

  const load = useCallback(() => {
    api.getIntegration().then(setSt).catch((e) => onError(errorText(e)));
  }, [onError]);
  useEffect(load, [load]);

  const toggle = async (on: boolean) => {
    setBusy(true);
    onError(null);
    try {
      setSt(await api.setIntegration(on));
      setChanged(true);
    } catch (e) {
      onError(errorText(e));
      load();
    } finally {
      setBusy(false);
    }
  };

  const rows: Array<{ label: string; value: string; ok: boolean }> = st
    ? [
        { label: "DOCKER_HOST 환경 변수", value: st.docker_host_value, ok: st.docker_host },
        { label: "docker 명령을 PATH에 등록", value: "docker, buildx, compose", ok: st.path && st.plugins },
        { label: "Docker context", value: "gorae", ok: st.context },
      ]
    : [];

  return (
    <Section title="Docker 연동">
      <div className="kv">
        <span>
          <div>터미널에서 docker 명령 사용</div>
          <div className="hint">사용자 환경 변수, PATH, docker context를 설정합니다. 끄면 이전 값으로 돌립니다.</div>
        </span>
        <Switch on={st?.enabled ?? false} label="터미널에서 docker 명령 사용" disabled={!st || busy || (!st.cli_available && !st.enabled)} onChange={(v) => void toggle(v)} />
      </div>
      {st && !st.cli_available && (
        <div className="mb-2.5 mt-1">
          <Alert tone="warn">docker.exe를 찾을 수 없습니다 ({st.cli_dir}). 설치가 온전한지 확인하세요.</Alert>
        </div>
      )}
      {rows.map((r) => (
        <div className="kv" key={r.label}>
          <span className="flex items-center gap-2.5">
            {r.ok ? <Check size={16} color="var(--ok)" strokeWidth={2.2} aria-label="설정됨" /> : <Minus size={16} color="var(--subtle)" aria-label="설정 안 됨" />}
            <span>{r.label}</span>
          </span>
          <span className="mono" style={{ color: "var(--muted)" }}>{r.ok ? r.value : "—"}</span>
        </div>
      ))}
      {st && (
        <div className="kv">
          <span className="flex items-center gap-2.5">
            {st.backup ? <Check size={16} color="var(--ok)" strokeWidth={2.2} aria-label="있음" /> : <Minus size={16} color="var(--subtle)" aria-label="없음" />}
            <span>이전 Docker Desktop 설정 백업</span>
          </span>
          <span className="mono" style={{ color: "var(--muted)" }}>{st.backup ? "config.json.bak" : "—"}</span>
        </div>
      )}
      {changed && <div className="hint pb-2 pt-1">이미 열려 있는 터미널은 새로 열어야 적용됩니다.</div>}
    </Section>
  );
}
