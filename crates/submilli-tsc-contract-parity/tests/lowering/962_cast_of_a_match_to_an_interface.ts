// result: 4
// A checked cast of a match array held as `unknown` to an interface the
// match satisfies (I-307, row `match-array-carrier`): TypeScript accepts
// it and JavaScript reads the match's `index` and `input`. The engine failed
// in codegen, "regex array declares groups", until `e319ffe7` (SUB-2466).
interface Hit {
  index: number;
  input: string;
}
function main(): number {
  const u: unknown = /b/.exec("abc");
  try {
    const h = u as Hit;
    return h.index + h.input.length;
  } catch {
    return 70;
  }
}
