// result: 0
// An object literal of no member at `object` where a value of type `{}` is near it
// (PRF-403, D-1977): each program is one that TypeScript accepts and the row leaves
// alone, an object there, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
const e: {} = 5;
let w: {} = 1;
const s: { q?: {} } = { q: 5 };
const h: { n?: {} } = {};
function case1(): string {
  const o: { q: object } = { ...s, q: {} };
  return typeof o.q;
}
function case2(): string {
  const o: { q: object } = { q: (w = {}) };
  w = 5;
  return `${typeof o.q},${typeof w}`;
}
function case3(): string {
  let x;
  x = e;
  x = {};
  const o: object = x;
  x = 5;
  return `${typeof o},${typeof x}`;
}
function case4(): string {
  let x;
  if (Math.random() < 2) {
    x = {};
  } else {
    x = {};
  }
  const o: { q: object } = { q: x };
  return typeof o.q;
}
function case5(): string {
  let r;
  r = { q: {} };
  const o: object = r.q;
  return JSON.stringify(o);
}
function case6(): string {
  const o: { p: {}; q: object } = { p: (h.n ??= 7), q: {} };
  return `${typeof o.p},${typeof o.q}`;
}
function case7(): string {
  let r;
  r = [{}];
  const o: object[] = [...r];
  return `${o.length},${typeof o[0]}`;
}
function case8(): string {
  let q;
  q = {};
  const o: { q: object } = { q };
  return typeof o.q;
}
function case9(): string {
  let r;
  r = [{ q: {}, n: 1 }];
  r.forEach((v) => {
    v.n += 1;
  });
  const o: object = r[0]!.q;
  return `${typeof o},${r[0]!.n}`;
}
function case10(): string {
  let r;
  r = { q: h.n ?? {}, n: 0 };
  r.n += 2;
  if (typeof r.q !== "object") {
    r.q = {};
  }
  const o: object = r.q;
  return `${typeof o},${r.n}`;
}
function case11(): string {
  const f = (...p: object[]): string => p.map((v) => typeof v).join();
  let r;
  r = {};
  return f({}, ...[r], ...[{ a: 1 }]);
}
function main(): number {
  check(1, case1(), "object");
  check(2, case2(), "object,number");
  check(3, case3(), "object,number");
  check(4, case4(), "object");
  check(5, case5(), "{}");
  check(6, case6(), "number,object");
  check(7, case7(), "1,object");
  check(8, case8(), "object");
  check(9, case9(), "object,2");
  check(10, case10(), "object,2");
  check(11, case11(), "object,object,object");
  return failed;
}
