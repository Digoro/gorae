import type { ReactNode } from "react";

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="sec">{title}</h2>
      <div className="card px-[18px] py-1.5">{children}</div>
    </section>
  );
}
