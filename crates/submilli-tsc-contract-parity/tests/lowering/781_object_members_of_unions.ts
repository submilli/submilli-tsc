// result: 0
// A plain call of a member of `Object`'s that a union's objects hold by
// name or inherit from `Object.prototype` (INT-089, I-453): the object's
// own property, or its class's method, where it has one, else
// `Object.prototype`'s.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface T {
  toString(): string;
}
interface S {
  toString(): string;
  k: number;
}
type B = { toString: () => string };
class K {
  v = 1;
}
class L {
  toString(): string {
    return "L";
  }
}
class F {
  toString = (): string => "f";
}
function plain(u: T | B): string {
  return u.toString();
}
function withPrimitives(u: T | B | string | number): string {
  return u.toString();
}
function ofInterfaces(u: T | S): string {
  return u.toString();
}
function withField(u: T | F): string {
  return u.toString();
}
class D {
  v = 1;
}
interface U {
  toString(): string;
  k?: number;
}
function withClasses(u: U | L | D): string {
  return u.toString();
}
function main(): number {
  check(plain(new K()) === "[object Object]", 1);
  check(plain({ toString: () => "b" }) === "b", 2);
  check(plain(new L()) === "L", 3);
  check(withPrimitives("s") === "s", 4);
  check(withPrimitives(5) === "5", 5);
  check(withPrimitives(new K()) === "[object Object]", 6);
  check(ofInterfaces({ k: 1 }) === "[object Object]", 7);
  check(ofInterfaces({ toString: () => "i" }) === "i", 8);
  check(withField(new F()) === "f", 9);
  check(withField(new K()) === "[object Object]", 10);
  check(withClasses(new L()) === "L", 11);
  check(withClasses(new D()) === "[object Object]", 12);
  check(withClasses({ toString: () => "u" }) === "u", 13);
  check(withClasses({ k: 1 }) === "[object Object]", 14);
  return failed;
}
