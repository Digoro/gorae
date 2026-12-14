// 0′ 단계 골격: 토큰이 적용된 빈 창. 실제 화면은 4단계에서 만든다.
export function App() {
  return (
    <div className="flex min-h-screen items-center justify-center">
      <div className="flex items-center gap-3">
        <span className="h-3 w-3 rounded-full bg-[var(--accent)]" />
        <h1 className="text-lg font-semibold">Gorae</h1>
        <span className="text-[var(--subtle)]">고래</span>
      </div>
    </div>
  );
}
