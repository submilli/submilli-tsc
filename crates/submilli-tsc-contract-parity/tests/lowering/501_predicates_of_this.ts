// result: 0
// trusts its guards: no body tests `this` for a `Leaf`
// Predicates of `this` (INT-054, D-357): `this is T`, `asserts this is T`
// and `asserts this` of an interface's method, own and inherited, of a
// top-level function, a function expression, an arrow function, an object
// literal's method and a function type; the reads after a call are the
// checker's narrowings of the receiver (a name, a field's value held in a
// `const`, the false branch, after an assertion), and the function is the function of its
// result with no predicate, held, passed and called as any other.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Tree {
  size: number;
  isLeaf(): this is Leaf;
  mustBeLeaf(): asserts this is Leaf;
  present(): asserts this;
}
interface Leaf extends Tree {
  value: number;
}
interface Branch extends Tree {
  kids: Tree[];
}
type LeafTest = () => this is Leaf;
let calls = 0;
function yes(): this is Leaf {
  calls = calls + 1;
  return true;
}
const no = function (): this is Leaf {
  calls = calls + 1;
  return false;
};
const arrowNo = (): this is Leaf => false;
function surely(): asserts this is Leaf {}
function there(): asserts this {}
function leaf(value: number): Leaf {
  return { size: 1, value, isLeaf: yes, mustBeLeaf: surely, present: there };
}
function branch(kids: Tree[]): Branch {
  return { size: kids.length, kids, isLeaf: no, mustBeLeaf: surely, present: there };
}
function total(t: Tree): number {
  if (t.isLeaf()) {
    return t.value;
  }
  return t.size * 100;
}
function falseBranch(t: Tree): number {
  if (!t.isLeaf()) {
    return -t.size;
  }
  return t.value;
}
type Holder = { t: Tree };
function viaPath(h: Holder): number {
  const t = h.t;
  return t.isLeaf() ? t.value : 0;
}
function asserted(t: Tree): number {
  t.mustBeLeaf();
  return t.value;
}
function truthy(t: Tree | undefined): number {
  const u: Tree = t ?? leaf(0);
  u.present();
  return u.size;
}
function main(): number {
  const l = leaf(7);
  const b = branch([l, leaf(2)]);
  check(total(l) === 7 && total(b) === 200, 1);
  check(falseBranch(l) === 7 && falseBranch(b) === -2, 2);
  check(viaPath({ t: l }) === 7 && viaPath({ t: b }) === 0, 3);
  check(asserted(l) === 7, 4);
  const sure: Tree = l;
  sure.mustBeLeaf();
  check(sure.value === 7, 5);
  check(truthy(undefined) === 1 && truthy(b) === 2, 6);
  // The function is the function of its result: held, passed, called.
  const test: LeafTest = arrowNo;
  const tests: LeafTest[] = [yes, no, test];
  check(tests.map((f) => (f() ? "y" : "n")).join("") === "ynn", 7);
  const shape = {
    size: 3,
    isLeaf(): this is Leaf {
      return false;
    },
  };
  check(!shape.isLeaf() && shape.size === 3, 8);
  check(typeof l.isLeaf === "function" && calls > 0, 9);
  const kids = b.kids.filter((k) => k.isLeaf());
  check(kids.length === 2, 10);
  return failed;
}
