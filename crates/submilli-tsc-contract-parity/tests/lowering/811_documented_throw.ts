// throws: Error: no 2
// console: 1
// A failing run through documented declarations (INT-118): the doc
// changes nothing of how the program runs.
/**
 * Fails for a number past one.
 *
 * @param n The number.
 * @returns The number.
 */
function fail(n: number): number {
  if (n > 1) {
    throw new Error("no " + String(n));
  }
  return n;
}
/** A class whose method fails. */
class Failing {
  /**
   * Fails.
   *
   * @param n The number.
   * @returns Never.
   */
  run(n: number): number {
    return fail(n);
  }
}
/**
 * The entry point.
 *
 * @returns Nothing: it throws.
 */
function main(): number {
  console.log(fail(1));
  return new Failing().run(2);
}
