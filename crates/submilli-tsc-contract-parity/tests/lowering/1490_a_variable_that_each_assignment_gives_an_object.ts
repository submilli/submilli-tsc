// result: 0
// A variable of no written type, a rest and a member that hold an object at `object`
// where a number might have been (PRF-412, D-2020 to D-2024): each program is one that
// TypeScript accepts and row `empty-object-type` leaves alone, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
const h: { n?: {} } = {};
const c: boolean = Math.random() < 2;
const oo: object = [1];
function case1(): string {
  let x;
  if (c) {
    x = {};
  } else {
    x = oo;
  }
  const o: object = x;
  return JSON.stringify(o);
}
function case2(): string {
  let x;
  x = h.n ?? {};
  if (typeof x !== "object") {
    x = oo;
  }
  const o: object = x;
  return JSON.stringify(o);
}
function case3(): string {
  let t;
  let r;
  r = { q: {} };
  t = [r, { q: {} }];
  t.reverse();
  t[1]!.q = {};
  const o: object = r.q;
  return `${typeof o},${t[1] === r}`;
}
function case4(): string {
  let r;
  let t;
  r = { q: {}, n: 1 };
  [[t]] = [[r]];
  t.n = 5;
  const o: object = r.q;
  return `${typeof o},${r.n}`;
}
function case5(): string {
  const { a, ...q } = { a: 1, b: {} };
  const o: { readonly b: object } = q;
  return `${a},${JSON.stringify(o)}`;
}
function case6(): string {
  let o: { q: object } = { q: {} };
  let p: {} = 1;
  ({ p, ...o } = { p: h.n ?? 7, q: {} });
  return `${typeof p},${JSON.stringify(o)}`;
}
function case7(): string {
  let z;
  z = { q: h.n ?? {} };
  let r;
  r = z;
  r.q = {};
  const o: object = r.q;
  z.q = 5;
  return `${typeof o},${typeof r.q}`;
}
function case8(): string {
  let t;
  t = [{ q: {} }];
  t = [{ q: h.n ?? {} }];
  t[0]!.q = {};
  const o: object = t[0]!.q;
  return JSON.stringify(o);
}
function case9(): string {
  let x;
  const g = (): number => {
    x = 5;
    return 1;
  };
  x = {};
  const o: object = x;
  const t = c ? g() : 0;
  return `${typeof o},${t},${typeof x}`;
}
function case10(): string {
  let r;
  r = [{}];
  Object.assign(r, [{}]);
  const o: object[] = r;
  return `${o.length},${typeof o[0]}`;
}
function main(): number {
  check(1, case1(), "{}");
  check(2, case2(), "{}");
  check(3, case3(), "object,true");
  check(4, case4(), "object,5");
  check(5, case5(), '1,{"b":{}}');
  check(6, case6(), 'number,{"q":{}}');
  check(7, case7(), "object,number");
  check(8, case8(), "{}");
  check(9, case9(), "object,1,number");
  check(10, case10(), "1,object");
  return failed;
}
