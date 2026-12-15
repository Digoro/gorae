// 표시용 서식. 규칙은 src-tauri/src/docker/model.rs와 같다(십진 단위).

export function formatSize(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1e6) return `${Math.round(bytes / 1e3)} KB`;
  if (bytes < 1e9) {
    const mb = bytes / 1e6;
    return mb < 10 ? `${mb.toFixed(1)} MB` : `${Math.round(mb)} MB`;
  }
  return `${(bytes / 1e9).toFixed(1)} GB`;
}

export function formatPercent(p: number): string {
  return p < 10 ? `${p.toFixed(1)}%` : `${Math.round(p)}%`;
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

/** 경로가 속한 드라이브를 목록에서 찾는다("D:\..." → "D:"). 대소문자 무시. */
export function driveOf<T extends { letter: string }>(path: string, drives: T[]): T | undefined {
  const l = path.slice(0, 2).toUpperCase();
  return drives.find((d) => d.letter.toUpperCase() === l);
}

export function samePath(a: string, b: string): boolean {
  const n = (p: string) => p.replace(/[\\/]+$/, "").toLowerCase();
  return n(a) === n(b);
}
