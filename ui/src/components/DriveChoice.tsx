import { formatSize } from "../format";
import type { Drive } from "../types";

/** 드라이브 하나를 고르는 줄. 첫 실행 화면과 설정의 "새 위치 선택"이 함께 쓴다. */
export function DriveChoice({
  drive, selected, disabled, note, onSelect, role,
}: {
  drive: Drive; selected: boolean; disabled?: boolean; note: string; onSelect: () => void; role: "radio" | "button";
}) {
  const accent = selected ? "var(--accent)" : "var(--line)";
  const lowSystem = drive.system;
  return (
    <button
      role={role === "radio" ? "radio" : undefined}
      aria-checked={role === "radio" ? selected : undefined}
      aria-pressed={role === "button" ? selected : undefined}
      disabled={disabled}
      onClick={onSelect}
      className="flex w-full items-center justify-between gap-4 rounded-[10px] border px-3.5 py-3 text-left text-sm"
      style={{ borderColor: accent, background: selected ? "var(--nav-on)" : "transparent", color: "var(--fg)", opacity: disabled ? 0.55 : 1 }}
    >
      <span className="flex items-center gap-3">
        {role === "radio" && (
          <span className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full border-2" style={{ borderColor: accent }}>
            <span className="h-2 w-2 rounded-full" style={{ background: selected ? "var(--accent)" : "transparent" }} />
          </span>
        )}
        <span>
          <span className="mono block break-all">{drive.path}</span>
          <span className="hint block">{note}</span>
        </span>
      </span>
      <span className="whitespace-nowrap text-[13px]" style={{ color: lowSystem ? "var(--warn)" : "var(--muted)" }}>
        여유 {formatSize(drive.free)}
      </span>
    </button>
  );
}

/** 엔진 데이터를 두기에 너무 좁은 드라이브(이미지 몇 개면 찬다). 선택할 수 없게 한다. */
export const MIN_FREE_BYTES = 5e9;
export const tooSmall = (d: Drive) => d.free < MIN_FREE_BYTES;

export function driveNote(d: Drive): string {
  if (tooSmall(d)) return `${d.letter} · 여유 공간이 부족합니다 (5 GB 이상 필요)`;
  return d.system ? `${d.letter} · 기본 위치` : d.letter;
}
