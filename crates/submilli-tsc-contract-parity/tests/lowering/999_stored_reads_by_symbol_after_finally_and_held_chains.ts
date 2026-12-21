// result: 0
// A function's own local holds a read whatever another function's
// closure reads by its name (I-699); a store a `finally` block's normal
// path does not pass reaches no read after it (I-700); a `?.` read stored
// at a declared type of an alias of a union, or with `undefined`, lowers
// (I-714); a function's own local a check or another value decides
// present before it is stored is stored as it is (I-694) (INT-144).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let G: number | undefined = 0;
let G_shadowing: number | undefined = 0;
let G_finallyStore: number | undefined = 0;
let G_finallyCheck: number | undefined = 0;
let G_nestedFinally: number | undefined = 0;
let G_guarded: number | undefined = 0;
let G_overwritten: number | undefined = 0;
let G_reassigned: number | undefined = 0;
const XS: number[] = [1];
function holding(xs: number[]): number {
  G = xs[5];
  let v = G;
  return v ?? 1;
}
function closing(): number {
  let v = 2;
  const g = (): number => v;
  return g();
}
function shadowing(xs: number[]): number {
  G_shadowing = xs[5];
  let Math = G_shadowing;
  return Math ?? 3;
}
function finallyStore(): number {
  G_finallyStore = XS[5];
  try {
    G_finallyStore = 1;
  } finally {
    XS.length;
  }
  return G_finallyStore + 1;
}
function finallyCheck(): number {
  G_finallyCheck = XS[5];
  try {
    G_finallyCheck = 1;
  } finally {
    if (G_finallyCheck === undefined) {
      XS.length;
    }
  }
  return 3;
}
function nestedFinally(xs: number[]): number {
  G_nestedFinally = 1;
  try {
    try {
      G_nestedFinally = xs[5];
    } finally {
      XS.length;
    }
  } finally {
    XS.length;
  }
  return G_nestedFinally ?? 7;
}
class Acc {
  total: number | undefined = 0;
  add(xs: number[]): number {
    const v = xs[5];
    if (v === undefined) {
      return 0;
    }
    this.total = v;
    return this.total + 1;
  }
}
function guarded(xs: number[]): number {
  const v = xs[5];
  if (v === undefined) {
    return 8;
  }
  G_guarded = v;
  return G_guarded + 1;
}
function overwritten(xs: number[]): number {
  let v = xs[5];
  v ??= 0;
  G_overwritten = v;
  return G_overwritten + 1;
}
function reassigned(xs: number[]): number {
  let [v] = xs;
  v = 3;
  G_reassigned = v;
  return G_reassigned + 1;
}
type Side = "left" | "right";
function sideOf(arr: { tag: Side }[]): number {
  const tag: Side | undefined = arr[1]?.tag;
  return tag === undefined ? 4 : 5;
}
function sideHeld(arr: { tag: Side }[]): number {
  const t = arr[1]?.tag;
  return t === undefined ? 6 : 7;
}
function main(): number {
  const six = [0, 1, 2, 3, 4, 5];
  check(holding(XS) === 1, 1);
  check(holding(six) === 5, 10);
  check(closing() === 2, 2);
  check(shadowing(XS) === 3, 3);
  check(shadowing(six) === 5, 11);
  check(finallyStore() === 2, 4);
  check(finallyCheck() === 3, 5);
  check(nestedFinally(XS) === 7, 6);
  check(nestedFinally(six) === 5, 12);
  const acc = new Acc();
  check(acc.add([]) === 0 && acc.add(six) === 6 && acc.total === 5, 13);
  check(guarded([]) === 8 && guarded(six) === 6, 14);
  check(overwritten([]) === 1 && overwritten(six) === 6, 15);
  check(reassigned([]) === 4, 16);
  check(sideOf([{ tag: "left" }]) === 4, 7);
  check(sideOf([{ tag: "left" }, { tag: "right" }]) === 5, 8);
  check(sideHeld([{ tag: "left" }]) === 6, 9);
  return failed;
}
