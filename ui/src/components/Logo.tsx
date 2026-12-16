// 브랜드 마크(docs/BRAND.md, docs/gorae/mark.svg). 틀 없이 굵기가 같은 둥근 선 하나, 가로 그라데이션 #0FC2A8 → #7BE8D6.
export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id="gorae-mark" gradientUnits="userSpaceOnUse" x1="4" y1="0" x2="96" y2="0">
          <stop offset="0" stopColor="#0FC2A8" />
          <stop offset="1" stopColor="#7BE8D6" />
        </linearGradient>
      </defs>
      <path
        d="M20 30 C32 30 46 36 50 52 C54 36 68 30 80 30 M50 52 V80 M12 88 Q26 80 40 88 T68 88 T92 88"
        transform="translate(0,-7)"
        stroke="url(#gorae-mark)"
        strokeWidth="14"
        strokeLinecap="round"
        strokeLinejoin="round"
        fill="none"
      />
    </svg>
  );
}
