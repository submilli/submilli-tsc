// result: 0
// Elements of a union of classes' instances by a key of several names
// (INT-085, D-507, I-376), and by a key of a type parameter of one name or
// several (I-400): the receiver held, then the key by its name, each name
// read as its member access reads it (the dispatch by class); a write by
// such a key writes each name's member as `=` by its name does.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  x = 1;
  y = 2;
  a = 0;
}
class B {
  x = 3;
  y = 4;
  b = 0;
}
class C {
  x = 5;
  get y(): number {
    return 60;
  }
  set y(v: number) {
    this.x = v;
  }
}
let log = "";
function recv<T>(v: T): T {
  log += "r";
  return v;
}
function key<K extends string>(k: K): K {
  log += "k";
  return k;
}
function read(u: A | B, k: "x" | "y"): number {
  return u[k];
}
function readOrdered(u: A | B | C, k: "x" | "y"): number {
  return recv(u)[key(k)];
}
function readGeneric<K extends "x" | "y">(u: A | B, k: K): number {
  return u[k];
}
function readOne<K extends "x">(u: A | B, k: K): number {
  return u[k];
}
function readMixed(u: A | { x: number; y: number }, k: "x" | "y"): number {
  return u[k];
}
// (PRF-021, D-935) union-member-write: each write by the key is in the
// branch of its receiver's class (O-25 rejects a write through the union),
// the receiver and the key still held in their order before it.
function write(u: A | B, k: "x" | "y", v: number): void {
  if (u instanceof A) {
    u[k] = v;
  } else {
    u[k] = v;
  }
}
function bump(u: A | B | C, k: "x" | "y"): number {
  const r = recv(u);
  const n = key(k);
  if (r instanceof A) {
    return (r[n] += 10);
  }
  if (r instanceof B) {
    return (r[n] += 10);
  }
  return (r[n] += 10);
}
function writeGeneric<K extends "x" | "y">(u: A | B | { x: number; y: number }, k: K): void {
  if (u instanceof A) {
    u[k] = 9;
  } else if (u instanceof B) {
    u[k] = 9;
  } else {
    u[k] = 9;
  }
}
function main(): number {
  check(read(new A(), "x") === 1, 1);
  check(read(new B(), "y") === 4, 2);
  check(readOrdered(new C(), "y") === 60 && log === "rk", 3);
  check(readOrdered(new B(), "x") === 3 && log === "rkrk", 4);
  check(readGeneric(new A(), "y") === 2 && readGeneric(new B(), "x") === 3, 5);
  check(readOne(new A(), "x") === 1 && readOne(new B(), "x") === 3, 6);
  check(readMixed(new A(), "y") === 2 && readMixed({ x: 7, y: 8 }, "x") === 7, 7);
  const a = new A();
  write(a, "y", 20);
  check(a.y === 20 && a.x === 1, 8);
  const b = new B();
  write(b, "x", 30);
  check(b.x === 30 && b.y === 4, 9);
  log = "";
  const c = new C();
  check(bump(c, "y") === 70 && c.x === 70 && log === "rk", 10);
  check(bump(b, "y") === 14 && b.y === 14 && log === "rkrk", 11);
  const o = { x: 0, y: 0 };
  writeGeneric(o, "y");
  writeGeneric(a, "x");
  check(o.y === 9 && o.x === 0 && a.x === 9, 12);
  return failed;
}
