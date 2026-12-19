// result: 0
// An element of a union of a class's instance and an array by an array
// index (INT-077, I-467): the class's field of that name, and the array's
// element by index, by a key of one number's type, a literal key and a
// `?.` (whose missing element is `undefined`); written by such a key, with
// a compound assignment and an update; of a readonly array, a type
// parameter's array (read and written), and two classes beside an array.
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
  0 = "a0";
  x = 1;
}
class B {
  0 = 3;
}
class N {
  0: string | number = "n0";
}
class M {
  0 = 1;
}
function byKey(u: A | number[], k: 0): string | number {
  return u[k];
}
function byLiteral(u: A | number[]): string | number {
  return u[0];
}
function chained(u: A | number[] | undefined): unknown {
  return u?.[0];
}
function readonlyArray(u: A | readonly number[]): unknown {
  return u[0];
}
function generic<T extends number[]>(u: A | T): unknown {
  return u[0];
}
// (PRF-021, D-935) union-member-write: each write is in the branch of its
// receiver's kind, the class's by `instanceof`, the array's after it (O-25
// rejects a write through the union); the reads stay the union's.
function genericWrite<T extends number[]>(u: M | T, k: 0): unknown {
  if (u instanceof M) {
    u[k] = 4;
    u[0] += 4;
    u[0]++;
  } else {
    u[k] = 4;
    u[0] += 4;
    u[0]++;
  }
  return u[0];
}
function twoClasses(u: A | B | number[], k: 0): unknown {
  return u[k];
}
function write(u: N | number[], k: 0): unknown {
  if (u instanceof N) {
    u[k] = 7;
  } else {
    u[k] = 7;
  }
  return u[k];
}
function compound(u: M | number[]): unknown {
  if (u instanceof M) {
    u[0] += 1;
    u[0]++;
  } else {
    u[0] += 1;
    u[0]++;
  }
  return u[0];
}
function main(): number {
  check(byKey(new A(), 0) === "a0", 1);
  check(byKey([5], 0) === 5, 2);
  check(byLiteral(new A()) === "a0", 3);
  check(byLiteral([6, 7]) === 6, 4);
  check(chained(new A()) === "a0", 5);
  check(chained([8]) === 8, 6);
  check(chained([]) === undefined, 7);
  check(chained(undefined) === undefined, 8);
  check(readonlyArray([9]) === 9 && readonlyArray(new A()) === "a0", 9);
  check(generic([10]) === 10 && generic(new A()) === "a0", 10);
  check(twoClasses(new B(), 0) === 3 && twoClasses([11], 0) === 11, 11);
  check(twoClasses(new A(), 0) === "a0", 12);
  const n = new N();
  const xs = [5];
  check(write(n, 0) === 7 && n[0] === 7, 13);
  check(write(xs, 0) === 7 && xs[0] === 7, 14);
  const m = new M();
  const ys = [5];
  check(compound(m) === 3 && m[0] === 3, 15);
  check(compound(ys) === 7 && ys[0] === 7, 16);
  const zs = [1];
  check(genericWrite(zs, 0) === 9 && zs[0] === 9, 17);
  check(genericWrite(new M(), 0) === 9, 18);
  return failed;
}
