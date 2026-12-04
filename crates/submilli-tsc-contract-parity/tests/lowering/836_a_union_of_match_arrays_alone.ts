// result: 0
// A union of regex match arrays alone (`RegExpMatchArray | RegExpExecArray`)
// is read and written through the match array's view (INT-120; the base
// failed the validator).
function f(x: RegExpMatchArray | RegExpExecArray, i: number): string { return x[i]; }
function w(x: RegExpMatchArray | RegExpExecArray, i: number): void { x[i] = "w"; }
function main(): number {
  const m = "abc".match(/b/);
  const e = /c/.exec("abc");
  if (m !== null && e !== null) {
    assert(f(m, 0) === "b", "match");
    assert(f(e, 0) === "c", "exec");
    w(e, 0);
    assert(f(e, 0) === "w", "written");
  }
  return 0;
}
