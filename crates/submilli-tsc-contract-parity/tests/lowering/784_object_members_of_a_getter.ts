// result: g g
// `Object`'s member `toString` called on a union's objects (INT-089,
// I-453), of a class's instance that defines it as a getter: JavaScript
// runs the function the getter returns; so does `String`. The pinned back
// end runs `Object.prototype.toString` (SUB-2528).
class G {
  get toString(): () => string {
    return () => "g";
  }
}
interface T {
  toString(): string;
}
type B = { toString: () => string };
function f(u: T | B): string {
  return u.toString();
}
function main(): string {
  return f(new G()) + " " + String(new G());
}
