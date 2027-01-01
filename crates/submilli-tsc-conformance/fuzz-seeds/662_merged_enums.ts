// result: 1|0|6|3|b|1
// Merged enums (INT-072, D-454): an enum declared more than once is one
// enum of every declaration's members, each set when its declaration runs;
// a function the program runs after the later declaration reads its
// members, a block's merged enum too, and a `const enum`'s members are
// their values anywhere.
enum E { A }
enum E { B = 1 }
enum S { A = "a" }
enum S { B = "b" }
const enum C { A = 1 }
const early = C.B;
const enum C { B = 2 }
function g(): number { return E.B; }
const after = g();
function local(): number {
  enum L { A = 2 }
  enum L { B = 3 }
  return L.A * L.B;
}
function main(): string {
  const s: S = S.B;
  return [E.A + E.B, E.A, local(), early + C.A, s, after].join("|");
}
