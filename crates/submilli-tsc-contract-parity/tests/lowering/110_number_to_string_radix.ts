// result: 0
// A number's text in another radix, as a JavaScript host writes it (node:
// the digits that tell the double from its neighbors; ECMA-262 leaves the
// algorithm to the implementation, as a generalization of radix 10's).
// Upstream defect, row `number-radix-digits`: the back end cuts a
// fraction at 32 digits, and past 2^53 writes digits the double does not
// have.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  check((255).toString(16) === "ff", 1);
  check((0.5).toString(2) === "0.1", 2);
  check((-255).toString(36) === "-73", 3);
  check((0.1).toString(2) === "0.0001100110011001100110011001100110011001100110011001101", 4);
  check((0.1).toString(36) === "0.3lllllllllm", 5);
  check((1e21).toString(36) === "5v1j4f4ds7c000", 6);
  return failed;
}
