// result: 0
// A call of a member ending a chain of its own in parentheses under `!`
// or a `satisfies` (INT-084, D-502, I-396): JavaScript's parentheses keep
// the reference, so the call passes the member's receiver (a built-in
// method an array holds at an object type reads it); where the inner
// chain finds no value, `!` throws a `TypeError` (O-42) before the
// arguments; a `satisfies` of a member that is not optional gives the
// `?.` call's `undefined`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let evaluated = 0;
function arg(i: number): number {
  evaluated++;
  return i;
}
type H = { at?: (i: number) => unknown; push(x: number): number };
function plain(x: { h: H } | undefined): unknown {
  return (x?.h.at!)(arg(0));
}
function tested(x: { h: H } | undefined): unknown {
  return (x?.h.at!)?.(1);
}
type F = (i: number) => unknown;
function wrapped(x: { at: F } | undefined): unknown {
  return (x?.at satisfies F | undefined)?.(1);
}
function throws(f: () => unknown): boolean {
  try {
    f();
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}
function main(): number {
  check(plain({ h: [5, 6] }) === 5, 1);
  check(tested({ h: [5, 6] }) === 6, 2);
  check(plain({ h: { at: (i: number) => i + 10, push: (x: number) => x } }) === 10, 3);
  check(evaluated === 2, 4);
  check(throws(() => plain(undefined)), 5);
  check(evaluated === 2, 6);
  check(wrapped([5, 6]) === 6, 7);
  check(wrapped(undefined) === undefined, 8);
  check(wrapped({ at: (i: number) => i * 10 }) === 10, 9);
  return failed;
}
