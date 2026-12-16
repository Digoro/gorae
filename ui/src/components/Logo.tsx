// docs/Gorae-design-handoff/assets/gorae-logo.svg 를 그린다. 몸통은 테마 액센트, 눈·볼·주름선은 원본처럼 테마와 무관한 검정
// (var(--bg)로 그리면 라이트 모드에서 눈이 흰색이 된다).
export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path fill="var(--accent)" d="M2 13c0-4 3.6-7 8-7 3.8 0 6.4 1.9 7.4 4.4 1-.6 2.3-1.9 2.6-3.2.6 2.8-.5 5.4-2.6 7C16.2 16.8 13.4 18 10 18c-4.4 0-8-2-8-5z" />
      <path d="M8.2 5.8V4.2M8.2 4.2C8.2 3 7.1 2.4 6.2 2.9M8.2 4.2C8.2 3 9.3 2.4 10.2 2.9" fill="none" stroke="var(--accent)" strokeWidth="1.1" strokeLinecap="round" />
      <circle cx="5.3" cy="4.1" r=".5" fill="var(--accent)" opacity=".75" />
      <circle cx="11.2" cy="4.3" r=".5" fill="var(--accent)" opacity=".75" />
      <path d="M5.2 15.2h4.2M7 16.5h4.6" fill="none" stroke="#09090b" strokeWidth=".7" strokeLinecap="round" opacity=".22" />
      <circle cx="4.6" cy="13.3" r=".9" fill="#09090b" opacity=".14" />
      <circle cx="6.5" cy="11.5" r="1" fill="#09090b" />
      <circle cx="6.9" cy="11.1" r=".3" fill="#fff" />
    </svg>
  );
}