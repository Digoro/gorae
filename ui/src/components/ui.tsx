import { Loader2 } from "lucide-react";
import type { ReactNode } from "react";
import type { StateKind } from "../types";

export type Tone = "ok" | "warn" | "bad" | "mute";

const TONE: Record<Tone, { color: string; bg: string }> = {
  ok: { color: "var(--ok)", bg: "var(--ok-bg)" },
  warn: { color: "var(--warn)", bg: "var(--warn-bg)" },
  bad: { color: "var(--bad)", bg: "var(--bad-bg)" },
  mute: { color: "var(--muted)", bg: "var(--mute-bg)" },
};

export function toneOf(kind: StateKind): Tone {
  switch (kind) {
    case "running": return "ok";
    case "failed":
    case "dead": return "bad";
    case "restarting":
    case "paused": return "warn";
    default: return "mute";
  }
}

export function toneColor(t: Tone) {
  return TONE[t].color;
}

/** 상태 배지. 색만으로 구분하지 않도록 글자를 항상 함께 보인다. */
export function Badge({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <span className="rounded-full px-2.5 py-[3px] text-xs font-medium" style={{ color: TONE[tone].color, background: TONE[tone].bg }}>
      {children}
    </span>
  );
}

export function Dot({ tone, size = 8 }: { tone: Tone; size?: number }) {
  return <span className="inline-block shrink-0 rounded-full" style={{ width: size, height: size, background: TONE[tone].color }} />;
}

/** 엔진 상태 알약(헤더, 설정). */
export function Pill({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <span className="inline-flex items-center gap-2 rounded-full px-3 py-[5px] text-[13px] font-medium" style={{ color: TONE[tone].color, background: TONE[tone].bg }}>
      <span className="h-[7px] w-[7px] rounded-full" style={{ background: TONE[tone].color }} />
      {children}
    </span>
  );
}

export function Spinner({ size = 26, color = "var(--warn)" }: { size?: number; color?: string }) {
  return <Loader2 size={size} color={color} className="animate-spin" aria-hidden="true" />;
}

export function Alert({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <div role="status" className="rounded-lg px-3 py-2.5 text-[13px]" style={{ color: TONE[tone].color, background: TONE[tone].bg }}>
      {children}
    </div>
  );
}