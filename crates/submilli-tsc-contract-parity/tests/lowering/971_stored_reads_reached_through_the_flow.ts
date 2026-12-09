// result: 0
// Row `missing-read-storage` (INT-141): the reads a store of a read that
// may find no value reaches through the control flow are checked there:
// through a branch's join, a loop's back edge, `&&=` (which keeps the
// value it held), a closure's read of a parameter's default and a field
// written in a constructor; a check or a store between them ends the
// path. A local that holds the place's value decides it as row
// `missing-value` does.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
let G: number | undefined = 0;
function joined(xs: number[], c: boolean): number {
  if (c) G = xs[5]; else G = 1;
  return G ?? 2;
}
function looped(xs: number[]): number {
  let s = 0;
  for (let i = 0; i < 3; i++) {
    s += G === undefined ? 10 : G;
    G = xs[i];
  }
  return s;
}
function kept(xs: number[]): number {
  G = xs[5];
  G &&= 2;
  return G === undefined ? 3 : G;
}
function overwritten(xs: number[]): number {
  G = xs[5];
  G = 4;
  return G + 0;
}
function guarded(xs: number[]): number {
  G = xs[5];
  if (G === undefined) return 5;
  return G + 100;
}
function closure(xs: number[], p: number | undefined = xs[5]): () => number {
  return () => p ?? 6;
}
class C {
  v: number | undefined = 0;
  constructor(xs: number[]) {
    this.v = xs[5];
  }
  get(): number {
    return this.v ?? 7;
  }
}
function held(xs: number[]): number {
  G = xs[5];
  const t = G;
  return t === undefined ? 8 : t;
}
function main(): number {
  check(joined([], true) === 2, "a branch's join");
  check(joined([], false) === 1, "a branch's join, the other branch");
  check(looped([1, 2]) === 4, "a loop's back edge");
  check(looped([]) === 30, "a loop's back edge, missing");
  check(kept([]) === 3, "&&= keeps the missing value");
  check(kept([0, 0, 0, 0, 0, 9]) === 2, "&&= of a present value");
  check(overwritten([]) === 4, "a store after it");
  check(guarded([]) === 5, "a check before the read");
  check(closure([])() === 6, "a closure's read of a parameter's default");
  check(new C([]).get() === 7, "a field written in a constructor");
  check(held([]) === 8, "a local that holds it");
  return failures;
}
