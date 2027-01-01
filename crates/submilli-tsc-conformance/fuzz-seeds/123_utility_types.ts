// result: 0
// Utility types, mapped types, template literal types and an
// intersection of object types, applied to concrete types: each is the
// type it gives.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function shapes(
  a: Partial<{ a: number; b: string }> | undefined,
  b: Record<string, number> | undefined,
  c: Pick<{ a: number; b: string }, "a"> | undefined,
  d: Readonly<{ a: number }> | undefined,
  e: Required<{ a?: number }> | undefined,
  f: Omit<{ a: number; b: string }, "a"> | undefined,
): number {
  return 1;
}
function operators(
  a: Exclude<"a" | "b" | "c", "a"> | undefined,
  b: Extract<"a" | "b" | 1, string> | undefined,
  c: NonNullable<string | null>,
  d: ReturnType<() => number>,
  e: Parameters<(a: number, b: string) => void> | undefined,
  f: Uppercase<"ab"> | undefined,
  g: `id-${string}` | undefined,
  h: ({ a: number } & { b: string }) | undefined,
): string {
  return c;
}
function main(): number {
  check(shapes(undefined, undefined, undefined, undefined, undefined, undefined) === 1, 1);
  check(operators(undefined, undefined, "c", 1, undefined, undefined, undefined, undefined) === "c", 2);
  check(operators("b", "a", "c", 2, undefined, "AB", undefined, undefined) === "c", 3);
  check(String(id<Partial<{ a: number }> | undefined>(undefined)) === "undefined", 4);
  check(id<Exclude<"a" | "b", "a">>("b") === "b", 5);
  return failed;
}
