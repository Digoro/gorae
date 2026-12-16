import { Boxes, Database, Layers, SlidersHorizontal } from "lucide-react";
import { formatSize } from "../format";
import { useStore } from "../store";
import logoLight from "../assets/logo.svg";
import logoDark from "../assets/logo-dark.svg";
import { Dot } from "./ui";
import type { Route } from "../types";

function NavButton({ active, onClick, icon, label, count }: { active: boolean; onClick: () => void; icon: React.ReactNode; label: string; count?: string }) {
  return (
    <button
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className="flex w-full items-center gap-2.5 rounded-lg border-0 px-2.5 py-[9px] text-left text-sm font-medium"
      style={{ background: active ? "var(--nav-on)" : "transparent", color: active ? "var(--fg)" : "var(--muted)" }}
    >
      {icon}
      <span className="flex-1">{label}</span>
      {count !== undefined && <span className="mono" style={{ color: "var(--subtle)" }}>{count}</span>}
    </button>
  );
}

export function Sidebar() {
  const { route, go, engine, containers, images, volumes, overview, theme } = useStore();
  const running = engine.kind === "running";
  const is = (n: Route["name"]) => route.name === n || (n === "containers" && route.name === "detail");
  const tone = running ? "ok" : engine.kind === "error" ? "bad" : engine.kind === "stopped" ? "mute" : "warn";
  return (
    <aside className="flex w-[232px] shrink-0 flex-col gap-6 border-r px-3.5 py-5" style={{ borderColor: "var(--line)", background: "var(--side)" }}>
      <div className="flex flex-col gap-1 px-2">
        {/* 로고 글자는 윤곽선으로 변환된 브랜드 파일을 그대로 쓴다(docs/BRAND.md). 어두운 배경에서는 흰 글자 판. */}
        <img src={theme === "dark" ? logoDark : logoLight} alt="Gorae" height={38} style={{ height: 38, width: "auto", alignSelf: "flex-start" }} />
        <span className="text-xs" style={{ color: "var(--subtle)" }}><b style={{ color: "var(--accent)", fontWeight: 700 }}>Docker</b> 엔진 매니저</span>
      </div>

      <nav aria-label="주 메뉴" className="flex flex-col gap-1">
        <NavButton active={is("containers")} onClick={() => go({ name: "containers" })} icon={<Boxes size={18} strokeWidth={1.8} />} label="컨테이너" count={running ? String(containers.length) : "—"} />
        <NavButton active={is("images")} onClick={() => go({ name: "images" })} icon={<Layers size={18} strokeWidth={1.8} />} label="이미지" count={running ? String(images.rows.length) : "—"} />
        <NavButton active={is("volumes")} onClick={() => go({ name: "volumes" })} icon={<Database size={18} strokeWidth={1.8} />} label="볼륨" count={running ? String(volumes.length) : "—"} />
        <NavButton active={is("settings")} onClick={() => go({ name: "settings" })} icon={<SlidersHorizontal size={18} strokeWidth={1.8} />} label="설정" />
      </nav>

      <div className="mt-auto flex flex-col gap-2 rounded-xl border p-3" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
        <div className="flex items-center gap-2 font-medium"><Dot tone={tone} />gorae 배포판</div>
        <Row k="Docker Engine" v={running && overview?.engine_version ? overview.engine_version : "—"} />
        <Row k="메모리" v={running && overview?.memory_bytes != null ? formatSize(overview.memory_bytes) : "—"} />
        <Row k="주소" v={`127.0.0.1:${engine.port}`} />
      </div>
    </aside>
  );
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex justify-between text-xs" style={{ color: "var(--muted)" }}>
      <span>{k}</span>
      <span className="mono !text-xs">{v}</span>
    </div>
  );
}