// result: 0
// A `??` on an element read keeps its right operand (row `missing-value`,
// D-228): TypeScript types `xs[i]` as `number`, so the `??` is the left
// operand's type, and the read still runs it when present. (A read that
// finds no value is INT-010's.)
function main(): number {
  const xs: number[] = [4, 5];
  const first = xs[0] ?? 9;
  if (first !== 4) return 1;
  const r: Record<string, string> = { a: "x" };
  const a = r["a"] ?? "d";
  if (a !== "x") return 2;
  return 0;
}
