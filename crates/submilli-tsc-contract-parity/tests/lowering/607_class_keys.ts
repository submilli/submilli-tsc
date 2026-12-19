// result: 0
// Elements of a class's instance and of a class by keys the run time
// decides: a key of several names read and written (`c[k]`, `k: "x" |
// "y"`, with a compound write and an update), a method called by a key
// that is no string literal (`c[k]()` of a `k: "m"`, `c[1]()`), a static
// read and written by a key that is no literal (`C[k]` of a `k: "s"`), a
// static of a key of several names; a union of subclasses' instances by
// a key, and keys of numbers' names; the receiver, then the key, then the
// value evaluated once each, in JavaScript's order.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
class Point {
  x: number = 1;
  y: number = 2;
  get sum(): number {
    return this.x + this.y;
  }
  m(): string {
    return "m" + this.x;
  }
  1(): number {
    return this.y * 10;
  }
}
class Registry {
  static s: number = 5;
  static t: number = 6;
  static u: string = "u";
}
class Base {
  x: number = 1;
  y: number = 2;
}
class Left extends Base {}
class Right extends Base {
  y: number = 20;
}
class Indexed {
  [0]: number = 5;
  [1]: number = 6;
  z: number = 7;
}
function key<K>(k: K): K {
  log += "k";
  return k;
}
function point(p: Point): Point {
  log += "p";
  return p;
}
function main(): number {
  const p = new Point();
  let k: "x" | "y" = Math.random() < 2 ? "y" : "x";
  check(p[k] === 2, 1);
  p[k] = 20;
  check(p.y === 20 && p.x === 1, 2);
  k = "x";
  p[k] += 5;
  check(p.x === 6, 3);
  const old = p[k]++;
  check(old === 6 && p.x === 7, 4);
  log = "";
  point(p)[key<"x" | "y">("y")] = (log += "v", 3);
  check(log === "pkv" && p.y === 3, 5);
  const g: "x" | "sum" = Math.random() < 2 ? "sum" : "x";
  check(p[g] === 10, 6);
  const mk: "m" = "m";
  check(p[mk]() === "m7", 7);
  check(p[1]() === 30, 8);
  log = "";
  check(point(p)[key<"m">("m")]() === "m7" && log === "pk", 9);
  const sk: "s" = "s";
  check(Registry[sk] === 5, 10);
  Registry[sk] = 50;
  check(Registry.s === 50, 11);
  Registry[sk] += 1;
  check(Registry.s === 51, 12);
  let two: "s" | "t" = Math.random() < 2 ? "t" : "s";
  check(Registry[two] === 6, 13);
  Registry[two] = 60;
  two = "s";
  check(Registry.t === 60 && Registry[two] === 51, 14);
  const mixed: "s" | "u" = Math.random() < 2 ? "u" : "s";
  check(Registry[mixed] === "u", 15);
  const { [k]: fromPattern } = p;
  check(fromPattern === 7, 16);
  [p[k]] = [8];
  check(p.x === 8, 17);
  const u: Left | Right = Math.random() < 2 ? new Right() : new Left();
  const uk: "x" | "y" = Math.random() < 2 ? "y" : "x";
  check(u[uk] === 20, 18);
  const ux: "x" = "x";
  // (PRF-021, D-935) union-member-write: the union of subclasses' instances
  // is written by the keys on each member, narrowed by `instanceof`.
  if (u instanceof Right) {
    u[uk] += 1;
    u[ux] = 4;
    check(u.y === 21 && u.x === 4 && (u[ux] = 9) === 9, 19);
  } else {
    u[uk] += 1;
    u[ux] = 4;
    check(u.y === 21 && u.x === 4 && (u[ux] = 9) === 9, 19);
  }
  const n = new Indexed();
  let j: 0 | 1 | "z" = Math.random() < 2 ? 1 : 0;
  check(n[j] === 6, 20);
  n[j] = 60;
  j = "z";
  check(n[1] === 60 && n[j] === 7, 21);
  return failed;
}
