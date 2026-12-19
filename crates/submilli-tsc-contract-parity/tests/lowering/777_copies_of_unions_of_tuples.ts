// result: 0
// An array literal that copies a union of tuples' value, which TypeScript
// types as the union of each member's copy (INT-089, I-420): the array of
// its elements, viewed as the union.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function count(...xs: [number] | [string, string]): number {
  return xs.length;
}
function spread(v: [number] | [string, string]): number {
  return count(...[...v]);
}
function copy(v: [number] | [string, string]): number {
  const c: [number] | [string, string] = [...v];
  return c.length;
}
function prefixed(v: [number] | [string, string]): string {
  const c: [number, number] | [number, string, string] = [7, ...v];
  let s = "";
  for (const x of c) {
    s += String(x);
  }
  return s;
}
function readonlyCopy(v: readonly [number] | readonly [string, string]): number {
  const c: [number] | [string, string] = [...v];
  // (PRF-021, D-935) union-member-write: the copy's first element written
  // in each tuple's branch (O-25 rejects the write through the union).
  if (c.length === 1) {
    c[0] = 5;
  } else {
    c[0] = "z";
  }
  return c.length;
}
function main(): number {
  check(spread(["a", "b"]) === 2, 1);
  check(spread([1]) === 1, 2);
  check(copy(["a", "b"]) === 2, 3);
  check(copy([1]) === 1, 4);
  check(prefixed(["a", "b"]) === "7ab", 5);
  check(prefixed([1]) === "71", 6);
  check(readonlyCopy(["a", "b"]) === 2, 7);
  check(readonlyCopy([1]) === 1, 8);
  return failed;
}
