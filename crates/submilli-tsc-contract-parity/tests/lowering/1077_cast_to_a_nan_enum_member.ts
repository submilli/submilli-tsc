// result: NaN,1,no
// A checked cast to an enum one of whose members is `NaN` (I-853): the value
// is the member, so the cast passes.
enum E { A = 0 / 0, B = 1 }
function g(u: unknown): string {
  try { return String(u as E); } catch (e) { return "no"; }
}
function main(): string { return [g(0 / 0), g(1), g(2)].join(","); }
