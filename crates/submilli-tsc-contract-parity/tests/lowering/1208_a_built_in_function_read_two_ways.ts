// result: true
// The function of a built-in constructor read by name off its value is the
// constructor's own. INT-131 (I-267).

function identityOfSame(x: NumberConstructor): boolean { return x.isInteger === Number.isInteger; }
function identityOfRuns(): string { return String(identityOfSame(Number)); }

function main(): string {
  return [
    identityOfRuns(),
  ].join(" / ");
}
