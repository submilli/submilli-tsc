// result: 0
// An element of a union whose member is an intersection with an array
// part (INT-033, I-169): the group that holds it viewed as its indexed
// part, decided by the tag, or the one group's receiver viewed as the
// union of its parts; read and written.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = number[];
function a(x: (number[] & { extra?: number }) | string): number | string { return x[0]; }
function b(x: (number[] & { extra?: number }) | number[], i: number): number { return x[i]; }
// (PRF-021, D-935) union-member-write: the write is made at the array type
// both members are.
function w(x: (number[] & { extra?: number }) | number[], i: number): void { const xs: number[] = x; xs[i] = 7; }
function c(x: (number[] & { e?: number }) | (string[] & { f?: string }), i: number): number | string { return x[i]; }
function al(x: (A & { e?: number }) | string, i: number): number | string { return x[i]; }
function ro(x: (readonly number[] & { e?: number }) | string, i: number): number | string { return x[i]; }
function tu(x: ([number, string] & { e?: number }) | string): number | string { return x[0]; }
function ks(x: (number[] & { e?: number }) | string, k: "0" | "1"): number | string { return x[k]; }
function main(): number {
  check(a([4]) === 4 && a("z") === "z", 1);
  check(b([4, 9], 1) === 9, 2);
  const xs: number[] = [1, 2];
  w(xs, 1);
  check(xs[1] === 7, 3);
  check(c([3], 0) === 3 && c(["t"], 0) === "t", 4);
  check(al([8], 0) === 8 && al("s", 0) === "s", 5);
  check(ro([6], 0) === 6 && ro("q", 0) === "q", 6);
  check(tu([5, "a"]) === 5 && tu("p") === "p", 7);
  check(ks([7, 8], "1") === 8 && ks("st", "1") === "t", 8);
  return failed;
}
