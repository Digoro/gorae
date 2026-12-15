// 시안의 스위치: role="switch", 40x22 트랙에 16px 손잡이.
export function Switch({ on, label, onChange, disabled }: { on: boolean; label: string; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className="relative h-[22px] w-10 shrink-0 rounded-[11px] border-0 p-0"
      style={{ background: on ? "var(--accent)" : "var(--line3)", opacity: disabled ? 0.6 : 1 }}
    >
      <span className="absolute top-[3px] h-4 w-4 rounded-full bg-white transition-[left] duration-150" style={{ left: on ? 21 : 3 }} />
    </button>
  );
}
