// result: a>none c>none 3 12 none>set none>set 3 103
// The literals a function returns on each way out, at a wider writable
// member of the function type it is held at (PRF-030, O-21): nothing else
// holds them, so a write through that type is theirs alone.
type Box = { v: string | null };
function made(h: () => Box): string {
  const box = h();
  const before = box.v ?? "none";
  box.v = box.v === null ? "set" : null;
  return `${before}>${box.v ?? "none"}`;
}
function lists(h: () => (string | null)[]): number {
  const list = h();
  list.push(null, "b");
  return list.length;
}
function parts(h: () => { a?: number; b?: number }): number {
  const part = h();
  part.b = (part.b ?? 10) + 1;
  return (part.a ?? 100) + part.b;
}
function main(): string {
  const out: string[] = [];
  for (const b of [true, false]) {
    out.push(made(() => (b ? { v: "a" } : { v: null })));
    out.push(
      made(() => {
        if (b) {
          return { v: "c" };
        }
        return { v: null };
      }),
    );
    out.push(`${lists(() => (b ? ["a"] : [null]))}`);
    out.push(`${parts(() => (b ? { a: 1 } : { b: 2 }))}`);
  }
  return out.join(" ");
}
