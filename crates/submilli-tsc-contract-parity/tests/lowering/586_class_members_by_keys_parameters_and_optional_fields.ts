// result: 0
// A class's members read, written and called by literal keys (`e["x"]`,
// `e["m"]()`, `E["s"]`, a key of one literal type), a constructor's
// parameter property read and written by its parameter's name, an
// optional field defined as `undefined` (`in`, `Object.keys`), and an
// `Error`'s `message` read by a pattern (INT-024's review, round 1).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class U {
  b?: string;
  c?: number = 3;
}
class W {
  sum: number;
  constructor(public a: number, public d: number = a * 2) {
    this.sum = a + 1;
    a = a + 1;
    this.sum += a;
  }
}
class E {
  x: number = 1;
  get g(): number { return this.x + 1; }
  m(): number { return this.x + 2; }
  static s: number = 4;
}
function main(): number {
  const u = new U();
  check("b" in u && Object.keys(u).length === 2 && Object.hasOwn(u, "b") && u.b === undefined, 1);
  u.b = "q";
  check(u.b === "q" && u.c === 3, 2);
  const w = new W(3);
  check(w.sum === 4 + 4 && w.a === 3 && w.d === 6, 3);
  const e = new E();
  check(e["x"] === 1 && e["g"] === 2 && e["m"]() === 3 && E["s"] === 4, 4);
  e["x"] = 5;
  check(e.x === 5, 5);
  const k = "x";
  check(e[k] === 5, 6);
  const err = new Error("abc");
  const { message } = err;
  check(message.length === 3, 7);
  return failed;
}
