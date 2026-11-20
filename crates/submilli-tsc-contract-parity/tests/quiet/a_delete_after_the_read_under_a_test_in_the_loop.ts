// result: 5
// A `delete` of `o.v` in parentheses after its read, under a test of `o.v`
// inside the loop: each iteration's read is narrowed by that iteration's
// test, which the `delete` comes after, so `delete-element-narrowing`
// does not fire (the loop starts before the test), and it runs as
// JavaScript.
interface Box {
  v?: number;
}
function f(o: Box): number {
  let s = 0;
  let n = 0;
  while (n < 2) {
    if (o.v !== undefined) {
      s = s + (o.v ?? 9);
      delete (o.v);
    }
    n = n + 1;
  }
  return s;
}
function main(): number {
  return f({ v: 5 });
}
