// result: 0
// A member of a union of classes' instances written by its class
// (INT-065, D-444): `=` as a statement and as a value, compound, update and
// logical assignments, a literal key, assignment patterns' targets, a
// setter, and a class beside the objects of no class.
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
  x: number = 1;
  y: number | undefined = undefined;
  a = 0;
}
class B {
  x: number = 2;
  y: number | undefined = 5;
  b = 0;
}
// (PRF-021, D-935) union-member-write: every write is made on each class of
// the union, narrowed by `instanceof`, so that it is the member's write of
// the class it is.
function assign(u: A | B): number {
  if (u instanceof A) u.x = 7;
  else u.x = 7;
  return u.x;
}
function asValue(u: A | B): number {
  if (u instanceof A) return (u.x = 8) + u.x;
  return (u.x = 8) + u.x;
}
function compound(u: A | B): number {
  if (u instanceof A) {
    u.x += 10;
    u.x++;
    --u.x;
    u.x *= 2;
  } else {
    u.x += 10;
    u.x++;
    --u.x;
    u.x *= 2;
  }
  return u.x;
}
function postfix(u: A | B): number {
  if (u instanceof A) {
    const before = u.x++;
    return before * 100 + u.x;
  }
  const before = u.x++;
  return before * 100 + u.x;
}
function logical(u: A | B): number {
  if (u instanceof A) {
    u.y ??= 9;
    return u.y;
  }
  u.y ??= 9;
  return u.y;
}
function keyed(u: A | B): number {
  if (u instanceof A) u["x"] = u["x"] + 5;
  else u["x"] = u["x"] + 5;
  return u["x"];
}
function patterns(u: A | B): number {
  if (u instanceof A) {
    ({ x: u.x } = { x: 7 });
    [u.x] = [u.x + 1];
  } else {
    ({ x: u.x } = { x: 7 });
    [u.x] = [u.x + 1];
  }
  return u.x;
}
class S {
  v = 1;
  get x(): number {
    return this.v * 10;
  }
  set x(n: number) {
    this.v = n;
  }
}
function setter(u: S | B): number {
  if (u instanceof S) u.x = 5;
  else u.x = 5;
  return u.x;
}
class E {
  kind: string = "e";
}
function mixed(r: E | { kind: string }): string {
  if (r instanceof E) r.kind = r.kind + "!";
  else r.kind = r.kind + "!";
  return r.kind;
}
function main(): number {
  check(assign(new A()) === 7 && assign(new B()) === 7, 1);
  check(asValue(new A()) === 16 && asValue(new B()) === 16, 2);
  check(compound(new A()) === 22 && compound(new B()) === 24, 3);
  check(postfix(new A()) === 102 && postfix(new B()) === 203, 4);
  check(logical(new A()) === 9 && logical(new B()) === 5, 5);
  check(keyed(new A()) === 6 && keyed(new B()) === 7, 6);
  check(patterns(new A()) === 8 && patterns(new B()) === 8, 7);
  check(setter(new S()) === 50 && setter(new B()) === 5, 8);
  check(mixed(new E()) === "e!" && mixed({ kind: "ok" }) === "ok!", 9);
  return failed;
}
