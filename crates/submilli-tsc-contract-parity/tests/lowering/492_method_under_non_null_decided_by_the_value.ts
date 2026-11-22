// result: 0
// A method under `!` whose values call it as a method and as an optional
// field (I-211, INT-052): a number calls `Number#toFixed`, an object the
// function its field holds, asserted present where it is read, before the
// arguments (O-42); so does a number held at an interface of the script
// whose method is optional (D-234), under `!` and narrowed.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Fixed = { toFixed?: (n: number) => string };
function fixed(x: number | Fixed, n: number): string {
  return x.toFixed!(n);
}
interface HasFixed {
  toFixed?(n: number): string;
}
function held(h: HasFixed): string {
  return h.toFixed!(1);
}
function narrowed(h: HasFixed): string {
  if (h.toFixed) {
    return h.toFixed(2);
  }
  return "none";
}
function main(): number {
  check(fixed(1.25, 1) === "1.3", 1);
  check(fixed(2, 2) === "2.00", 2);
  check(fixed({ toFixed: (n: number) => "o" + n }, 3) === "o3", 3);
  check(held(1.25) === "1.3" && held({ toFixed: (n: number) => "h" }) === "h", 4);
  check(narrowed(1.25) === "1.25" && narrowed({}) === "none", 5);
  return failed;
}
