// A top-level `let` that one function tests, reads and assigns, calling no
// function: no call may assign it between the test and the read.
let flag: string | null = null;
function global(): number {
  if (flag === null || flag.length === 0) {
    flag = "set";
    return 0;
  }
  return flag.length;
}
function main(): string {
  return String(global()).concat(String(global()));
}
