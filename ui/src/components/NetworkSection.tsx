import { useEffect, useState } from "react";
import { api } from "../api";
import { errorText } from "../format";
import { useStore } from "../store";
import type { Network } from "../types";
import { Section } from "./Section";
import { Alert } from "./ui";

const EMPTY: Network = { http_proxy: "", https_proxy: "", no_proxy: "", ca_cert: "" };

// 사내망용: dockerd가 이미지를 받을 때 쓰는 프록시와 사내 CA 인증서. 엔진을 다시 시작하면 적용된다.
export function NetworkSection({ onError }: { onError: (m: string | null) => void }) {
  const { engine, engineBusy, restartEngine } = useStore();
  const [net, setNet] = useState<Network>(EMPTY);
  const [saved, setSaved] = useState<Network>(EMPTY);
  const [justSaved, setJustSaved] = useState(false);

  useEffect(() => {
    api.getNetwork().then((n) => { setNet(n); setSaved(n); }).catch((e) => onError(errorText(e)));
  }, [onError]);

  const dirty = JSON.stringify(net) !== JSON.stringify(saved);
  const set = (k: keyof Network) => (e: React.ChangeEvent<HTMLInputElement>) => {
    setNet({ ...net, [k]: e.target.value });
    setJustSaved(false);
  };
  const save = async () => {
    onError(null);
    try {
      await api.setNetwork(net);
      setSaved(net);
      setJustSaved(true);
    } catch (e) {
      onError(errorText(e));
    }
  };
  const browse = async () => {
    const p = await api.pickCaFile().catch(() => null);
    if (p) { setNet({ ...net, ca_cert: p }); setJustSaved(false); }
  };

  const field = (k: keyof Network, label: string, hint: string, placeholder: string) => (
    <div className="kv">
      <label htmlFor={`net-${k}`}><div>{label}</div><div className="hint">{hint}</div></label>
      <input
        id={`net-${k}`}
        value={net[k]}
        onChange={set(k)}
        placeholder={placeholder}
        spellCheck={false}
        className="mono w-[340px] max-w-[50%] rounded-lg border px-3 py-2"
        style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--fg)" }}
      />
    </div>
  );

  return (
    <Section title="네트워크 (사내망)">
      {field("http_proxy", "HTTP 프록시", "이미지를 받을 때 쓰는 프록시. 비우면 쓰지 않습니다", "http://proxy.example.com:8080")}
      {field("https_proxy", "HTTPS 프록시", "보통 HTTP 프록시와 같은 주소", "http://proxy.example.com:8080")}
      {field("no_proxy", "프록시 제외", "쉼표로 구분한 주소·대역", "localhost,10.0.0.0/8")}
      <div className="kv">
        <label htmlFor="net-ca_cert"><div>사내 CA 인증서</div><div className="hint">PEM 파일(.pem, .crt). 사내 프록시나 사설 레지스트리를 신뢰하게 합니다</div></label>
        <span className="flex w-[340px] max-w-[50%] gap-2">
          <input
            id="net-ca_cert"
            value={net.ca_cert}
            onChange={set("ca_cert")}
            placeholder="C:\certs\corp-ca.pem"
            spellCheck={false}
            className="mono min-w-0 flex-1 rounded-lg border px-3 py-2"
            style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--fg)" }}
          />
          <button className="btn" style={{ padding: "6px 12px", fontSize: 13 }} onClick={() => void browse()}>찾아보기…</button>
        </span>
      </div>
      <div className="flex items-center justify-end gap-2.5 py-2.5">
        {justSaved && !dirty && (
          engine.kind === "running" ? (
            <>
              <span className="hint" role="status">저장했습니다. 엔진을 재시작하면 적용됩니다.</span>
              <button className="btn" disabled={engineBusy} onClick={() => void restartEngine()}>지금 재시작</button>
            </>
          ) : (
            <Alert tone="ok">저장했습니다. 다음 엔진 시작부터 적용됩니다.</Alert>
          )
        )}
        <button className="btn btn-primary" onClick={() => void save()} disabled={!dirty} style={{ opacity: dirty ? 1 : 0.6 }}>저장</button>
      </div>
    </Section>
  );
}
