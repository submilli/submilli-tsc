// result: 0
// `delete` of an optional property (INT-035, CD-009), its evaluation: the
// receiver once, then a key that is no literal (a call of one literal
// type, a constant), then the removal, in a statement, as a value, in a
// closure and as an operand; of a field that holds a function, and of the
// optional `cause` of an `Error` of the global scope (whose members are
// read through `in` and `Object.hasOwn`: a read of one is INT-024's).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Box {
  p?: number;
  f?: () => number;
}
let order = "";
const shared: Box = { p: 1 };
function pick(): Box {
  order = order + "receiver,";
  return shared;
}
function key(): "p" {
  order = order + "key,";
  return "p";
}
const K = "p";
function has(o: Box): boolean {
  return "p" in o;
}
function main(): number {
  // The receiver, then the key, each once.
  check(delete pick()[key()] && order === "receiver,key," && !("p" in shared), 1);
  shared.p = 2;
  order = "";
  check(delete pick()[K] && order === "receiver," && !has(shared), 2);
  // As a value of a `const`, in a template and in a condition.
  const b: Box = { p: 3 };
  const removed = delete b.p;
  check(removed === true && `${delete b.p}` === "true", 3);
  let n = 0;
  if (delete b.p) {
    n = 1;
  }
  check(n === 1, 4);
  // In a closure, of a value it captures.
  const c: Box = { p: 4 };
  const clear = (): boolean => delete c.p;
  check(clear() && !("p" in c), 5);
  // A field that holds a function.
  const withF: Box = { f: () => 5 };
  check(withF.f !== undefined && withF.f() === 5, 6);
  check(delete withF.f && withF.f === undefined && Object.keys(withF).length === 0, 7);
  // `Error`'s optional `cause`.
  const e = new Error("m", { cause: 1 });
  check("cause" in e && Object.hasOwn(e, "cause"), 8);
  check(delete e.cause && !("cause" in e) && !Object.hasOwn(e, "cause"), 9);
  check(Object.hasOwn(e, "message"), 10);
  return failed;
}
