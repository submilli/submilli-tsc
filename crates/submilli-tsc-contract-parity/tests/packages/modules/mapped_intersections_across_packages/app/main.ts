// result: 2 1 5 4,3 6 p,7 TypeError 1 TypeError 2 TypeError
import { type Around, type Based, cast, Kept, make, read, rest, type Store } from "@test/mapped";

function stored<T extends object>(s: Store<T>, x: number): number {
  s.set({ ...s.held, x });
  return s.held.x;
}
// The package's declarations, tested by the members TypeScript knows.
function around<T extends { a: number }>(u: unknown): number {
  return (u as Around<T>).texts[0]!.p.x;
}
function based<T>(u: unknown): number {
  return (u as Based<T>).v.x;
}
function failed(run: () => number): string {
  try {
    return String(run());
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "other";
  }
}

function main(): string {
  const made = make({ a: 5 });
  const kept = new Kept<{ a: number }>({ x: 2 });
  kept.set({ x: 4, a: 3 });
  const both = `${kept.held.x},${kept.held.a}`;
  const others = rest({ a: "p", c: 7 });
  const tested = [
    failed(() => cast<{ a: number }>({ x: "s" }).x),
    failed(() => around<{ a: number }>({ texts: [{ p: { x: 1, a: "s" } }] })),
    failed(() => around<{ a: number }>({ texts: [{ p: { x: 1, a: 5 } }] })),
    failed(() => based<{}>({ v: { x: 2 }, z: 1 })),
    failed(() => based<{}>({ v: { x: "s" }, z: 1 })),
  ];
  return `${read<{ a: number }>({ a: 1, x: 2 })} ${made.x} ${made.a} ${both} ${stored(kept, 6)} ${others.b},${others.c} ${tested.join(" ")}`;
}
