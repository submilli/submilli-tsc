// result: x!
// A `case` test assigns `s` a string: past the `switch` the pin reads `s`
// as the `number` it held before; in `submilli` mode it has its declared
// type (row `case-test-assignment`, O-187, PRF-026), and the test after
// it takes the string.
function main(): string {
  let k = 0;
  let s: string | number = 1;
  switch (k) { case (s = "x", 0): break; }
  return typeof s === "string" ? s.concat("!") : String(s + 1);
}
