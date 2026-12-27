// result: 0
// A union of regex match arrays alone (`RegExpMatchArray | RegExpExecArray`)
// is read and written through the match array's view (INT-120; the base
// failed the validator).
function f(x: RegExpMatchArray | RegExpExecArray, i: number): string { return x[i]; }
// (PRF-021, D-935) union-member-write: the write is through the value held
// at the match arrays' array type (O-25 rejects a write through the union).
function w(x: RegExpMatchArray | RegExpExecArray, i: number): void { const v: (string | undefined)[] = x; v[i] = "w"; }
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
