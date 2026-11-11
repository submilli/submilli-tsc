// result: 0
// A NaN position of lastIndexOf is the end of the string (ECMA-262: NaN
// becomes +Infinity). Upstream defect, row `last-index-of-nan`: the back
// end reads it as 0.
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
  check("abc".lastIndexOf("c", NaN) === 2, 1);
  check("abc".lastIndexOf("", NaN) === 3, 2);
  check("abc".lastIndexOf("a", NaN) === 0, 3);
  return failed;
}
