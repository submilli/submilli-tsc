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
let G_looped: number | undefined = 0;
let G_kept: number | undefined = 0;
let G_overwritten: number | undefined = 0;
let G_guarded: number | undefined = 0;
let G_held: number | undefined = 0;
function joined(xs: number[], c: boolean): number {
  if (c) G = xs[5]; else G = 1;
  return G ?? 2;
}
function looped(xs: number[]): number {
  let s = 0;
  for (let i = 0; i < 3; i++) {
    s += G_looped === undefined ? 10 : G_looped;
    G_looped = xs[i];
  }
  return s;
}
function kept(xs: number[]): number {
  G_kept = xs[5];
  G_kept &&= 2;
  return G_kept === undefined ? 3 : G_kept;
}
function overwritten(xs: number[]): number {
  G_overwritten = xs[5];
  G_overwritten = 4;
  return G_overwritten + 0;
}
function guarded(xs: number[]): number {
  G_guarded = xs[5];
  if (G_guarded === undefined) return 5;
  return G_guarded + 100;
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
  G_held = xs[5];
  const t = G_held;
  return t === undefined ? 8 : t;
}
function main(): number {
  check(joined([], true) === 2, "a branch's join");
  check(joined([], false) === 1, "a branch's join, the other branch");
  // The first pass reads `G_looped`'s initial 0.
  check(looped([1, 2]) === 3, "a loop's back edge");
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
