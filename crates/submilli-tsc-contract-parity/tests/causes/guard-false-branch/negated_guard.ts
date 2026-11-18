// result: small:5,none:undefined,none:50
// sites: 6
// The row's program with the guard negated: the branch taken where it
// returned false reads the value as `undefined`, and it is a number.
// Row `guard-false-branch` of docs/divergences.md §7: the back end runs it otherwise.
function isSmall(x: number | undefined): x is number {
  return x !== undefined && x < 10;
}
function show(v: number | undefined): string {
  if (!isSmall(v)) {
    // (JavaScript: `String(50)`.)
    return "none:" + String(v);
  }
  return "small:" + String(v);
}
function main(): string {
  return show(5) + "," + show(undefined) + "," + show(50);
}
