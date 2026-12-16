import { useEffect, useRef, type ReactNode } from "react";

/** 앱 안 확인 대화상자. 되돌릴 수 없는 동작 앞에 쓴다. Esc나 바깥을 누르면 취소. */
export function ConfirmDialog({
  title, children, confirmLabel, busy = false, danger = true, onConfirm, onCancel,
}: {
  title: string;
  children: ReactNode;
  confirmLabel: string;
  busy?: boolean;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    cancelRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [busy, onCancel]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: "rgba(0,0,0,0.5)" }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <div role="alertdialog" aria-modal="true" aria-label={title} className="card w-full max-w-[440px] p-5" style={{ background: "var(--surface)" }}>
        <h2 className="m-0 text-[17px] font-semibold">{title}</h2>
        <div className="mt-2 text-[14px]" style={{ color: "var(--fg2)" }}>{children}</div>
        <div className="mt-5 flex justify-end gap-2">
          <button ref={cancelRef} className="btn" onClick={onCancel} disabled={busy}>취소</button>
          <button
            className="btn"
            onClick={onConfirm}
            disabled={busy}
            style={danger ? { background: "var(--bad)", borderColor: "var(--bad)", color: "#fff", fontWeight: 600, opacity: busy ? 0.6 : 1 } : { opacity: busy ? 0.6 : 1 }}
          >
            {busy ? "처리하는 중…" : confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
