// result: 0
// Methods (INT-039): a computed method's key runs before its value, in the
// order of the literal's members (row `computed-methods`, O-61); a generic
// method is called at each call's type arguments, converted where its
// property is plain (`InstantiateFunction`, D-326), and passed as it is to
// a generic member of its type parameters by position.
let failed = 0;
let order = "";
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function key<K extends string>(name: K): K {
  order = order + name;
  return name;
}
interface Mapper {
  map(xs: number[]): number[];
}
interface Same {
  f<A>(a: A): A;
}
function apply(o: { f(x: number): number }): number {
  return o.f(2);
}
function main(): number {
  const o = {
    [key("a")](): number {
      return 1;
    },
    b: key("b"),
    [key("c")](n: number): number {
      return n + 1;
    },
  };
  check(order === "abc", 1);
  check(o.a() === 1 && o.b === "b" && o.c(2) === 3, 2);
  const g = {
    id<T>(x: T): T {
      return x;
    },
    pair<T, U>(x: T, y: U): [T, U] {
      return [x, y];
    },
  };
  check(g.id(3) === 3 && g.id("s") === "s" && g.pair(1, "u")[1] === "u", 3);
  const m: Mapper = {
    map<T>(xs: T[]): T[] {
      return xs.slice(0, 1);
    },
  };
  check(m.map([4, 5]).length === 1 && m.map([6])[0] === 6, 4);
  const s: Same = {
    f<T>(a: T): T {
      return a;
    },
  };
  check(s.f(5) === 5 && s.f("x") === "x", 5);
  check(apply({ f<T>(x: T): T { return x; } }) === 2, 6);
  return failed;
}
