// result: 0
// A nested object pattern of a parameter whose defaulted property the
// parameter's own default has none of (INT-098, I-2786): JavaScript reads it
// of the argument all the same; a value there that is not of the name's type,
// which TypeScript does not see (row `default-lacks-property`), throws.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function sum({ s, q: { u, t = 0 } } = { s: 1, q: { u: 2 } }): number {
  return s + u + t;
}
class C {
  m({ q: { k, z = "d" } } = { q: { k: 3 } }): string {
    return `${z}${k}`;
  }
}
function size({ q: { u, w = [1] } } = { q: { u: 1 } }): number {
  return u + w.length;
}
// A value of no such property that is no plain object: TypeScript takes a
// string at `{}` and an array at `{ length: number }`.
function of({ q: { t = 9 } } = { q: {} }): number { return t; }
function long({ q: { length, t = "d" } } = { q: { length: 1 } }): string { return `${length}${t}`; }
class T { get t(): number { return 7; } }
function main(): number {
  check(sum() === 3, 1);
  const more = { s: 1, q: { u: 2, t: 40 } };
  check(sum(more) === 43, 2);
  const none = { s: 1, q: { u: 2, t: undefined } };
  check(sum(none) === 3, 3);
  check(new C().m() === "d3" && new C().m({ q: { k: 4 } }) === "d4", 4);
  const q = { k: 5, z: "e", u: 1, w: [1, 2, 3] };
  check(new C().m({ q }) === "e5" && size({ q }) === 4 && size() === 2, 5);
  const other = { s: 1, q: { u: 2, t: "x" } };
  let thrown = false;
  try {
    sum(other);
  } catch (e) {
    thrown = e instanceof TypeError;
  }
  check(thrown, 6);
  check(of({ q: "abc" }) === 9 && of({ q: 5 }) === 9 && of({ q: false }) === 9 && of({ q: 1n }) === 9, 7);
  check(of({ q: [1] }) === 9 && of({ q: () => 1 }) === 9 && of({ q: new Uint8Array(2) }) === 9, 8);
  check(of({ q: new Map([[1, 1]]) }) === 9 && of({ q: new T() }) === 7 && of() === 9, 9);
  check(long({ q: [1, 2] }) === "2d" && long({ q: { length: 3 } }) === "3d" && long() === "1d", 10);
  // A function that `Object.assign` gave the property has it.
  check(of({ q: Object.assign((): number => 1, { t: 5 }) }) === 5, 11);
  check(of({ q: Object.assign((): number => 1, { v: 5 }) }) === 9, 12);
  check(sum({ s: 1, q: Object.assign((): number => 1, { u: 3, t: 5 }) }) === 9, 13);
  return failed;
}
