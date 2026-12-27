// result: 0
// An object's own property of the name `__proto__`, which a shorthand, a
// method and a computed key make (row `prototype-mutation`, O-85, PRF-009,
// rejects the one that sets a prototype), and a class's own fields of the
// names, read and destructured.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C { __proto__ = 2; prototype = 1; }
function main(): number {
  const __proto__ = 1;
  const s = { __proto__, b: 2 };
  check(s.__proto__ === 1 && s.b === 2, 1);
  const c = { ["__proto__"]: 5 };
  check(c.__proto__ === 5 && JSON.stringify(c) === '{"__proto__":5}', 2);
  const m = { __proto__(): number { return 3; } };
  check(m.__proto__() === 3, 3);
  let x = 0;
  ({ __proto__: x } = c);
  const { __proto__: y } = c;
  check(x === 5 && y === 5, 4);
  const o = new C();
  check(o.__proto__ === 2 && o.prototype === 1, 5);
  return failed;
}
