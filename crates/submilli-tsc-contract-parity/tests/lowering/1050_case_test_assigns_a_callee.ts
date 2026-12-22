// result: 2
// A `case` test assigns `f` another function: the call after the `switch`
// calls the one it holds (row `case-test-assignment`, O-187, PRF-026: the
// read has its declared type past the test).
function a(): number { return 1; }
function b(): number { return 2; }
function main(): number {
  let k = 0;
  let f: () => number = a;
  switch (k) { case (f = b, 0): break; }
  return f();
}
