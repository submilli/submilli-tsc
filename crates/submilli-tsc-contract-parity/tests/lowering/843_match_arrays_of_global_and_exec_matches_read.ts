// result: 0
// A union of match arrays is read through the `RegExpMatchArray` view,
// which a global match's plain array and an exec array both are (INT-120
// rust review, round 4).
function m(x: RegExpMatchArray | RegExpExecArray, i: number): string | undefined { return x[i]; }
function s(x: string[] | RegExpMatchArray, i: number): string | undefined { return x[i]; }
function main(): number {
  const all = "aba".match(/a/g)!;
  assert(m(all, 1) === "a", "a global match's array");
  const exec = /(b)/.exec("ab")!;
  assert(m(exec, 1) === "b", "an exec array");
  assert(s(["p", "q"], 1) === "q" && s(all, 0) === "a", "plain arrays and a global match");
  return 0;
}
