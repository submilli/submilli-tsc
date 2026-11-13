// result: 0
// Interfaces that extend others (CD-005, `extends`): a callable interface
// that inherits its call signature from another, generic and not, called
// through each. (A base that is an alias of a function type is script
// 167, in the ledger.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Op {
  (x: number): number;
}
interface NamedOp extends Op {}
interface Mapper<T> {
  (x: T): T;
}
interface NumberMapper extends Mapper<number> {}
interface Transform<T> extends Mapper<T> {}
function double(x: number): number {
  return x * 2;
}
function shout(x: string): string {
  return x.toUpperCase();
}
function apply(op: NamedOp, x: number): number {
  return op(x);
}
function applyNumber(op: NumberMapper, x: number): number {
  return op(x);
}
function applyTo<T>(f: Transform<T>, x: T): T {
  return f(x);
}
function main(): number {
  check(apply(double, 2) === 4, 1);
  check(applyNumber(double, 3) === 6, 2);
  check(applyTo<number>(double, 4) === 8, 3);
  check(applyTo<string>(shout, "ab") === "AB", 4);
  const op: NamedOp = double;
  check(op(6) === 12, 5);
  return failed;
}
