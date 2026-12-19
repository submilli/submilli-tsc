// result: 0
// The forms of INT-103's error roots that run: the fix of a call under
// TS2722 of a member ending a chain of its own in parentheses, of a
// generic argument (I-483); a generic call of a closure inside an object
// literal (I-519's fixed form); values typed through an alias (I-482's
// fixed forms).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type H<T> = { at?: (i: T) => T };
function asserted<T>(x: { h: H<T> } | undefined, t: T): T {
  return (x?.h.at!)(t);
}
function viaClosure<T extends { w?: number }>(o: { a?: (x: T) => void }, t: T): number {
  if (o.a) {
    o.a(t);
  }
  return 2;
}
type S = number;
function mk(): S {
  return 4;
}
function main(): number {
  check(asserted({ h: { at: (i: number): number => i * 2 } }, 21) === 42, 1);
  let n = 0;
  // (PRF-020, D-933: the second argument is declared at the constraint's
  // own type: `T` inferred `{}` fails `{ w?: number }` strictly, which
  // rejects the object literal by O-21.)
  const blank: { w?: number } = {};
  check(viaClosure({ a: (x: { w?: number }): void => { n = 7; } }, blank) === 2 && n === 7, 2);
  const t = mk();
  const o = { t, k: 1 as unknown as S };
  check(o.t + o.k === 5, 3);
  const r = [mk()];
  check(r[0] === 4, 4);
  return failed;
}
