// throws: Error: evolved 2
// A failing run of an evolving array (INT-119): its elements read at the
// flow type after its pushes.
function main(): number {
  const xs = [];
  xs.push(1);
  xs.push(2);
  if (xs[1] === 2) {
    throw new Error("evolved " + xs.length);
  }
  return 0;
}
