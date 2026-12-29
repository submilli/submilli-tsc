// result: 0
// console: 16
// More documented forms (INT-118): a merged enum, a bodiless optional
// method (an instance field and a static global), a `for` head's first
// name, and an abstract method of a destructured parameter that a
// subclass implements (D-664 (8)).
let failed = 0;
/**
 * Records the check `id` that fails.
 *
 * @param ok Whether the check holds.
 * @param id The check's number.
 */
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
/** The first part. */
enum Color {
  /** Red. */
  Red,
}
/** The second part. */
enum Color {
  /** Blue. */
  Blue = 5,
}
/** A class of bodiless optional methods. */
class Opt {
  /**
   * Absent until written.
   *
   * @returns A number.
   */
  m?(): number;
  /**
   * Absent until written, static.
   *
   * @returns A number.
   */
  static s?(): number;
}
/** A base of an abstract method. */
abstract class Shape {
  /**
   * The area of a box.
   *
   * @param box The box.
   * @returns Its area.
   */
  abstract area({ w, h }: { w: number; h: number }): number;
}
/** A shape that implements it. */
class Rect extends Shape {
  /**
   * The area of a box.
   *
   * @param box The box.
   * @returns Its area.
   */
  area({ w, h }: { w: number; h: number }): number {
    return w * h;
  }
}
/**
 * The entry point.
 *
 * @returns The first failing check, or 0.
 */
function main(): number {
  check(Color.Red === 0 && Color.Blue === 5, 1);
  const o = new Opt();
  check(o.m === undefined, 2);
  // (PRF-024, D-949) method-slot-write: an assignment of the method is
  // rejected; `Object.assign` writes the instance's own property alike.
  // (PRF-158) method-write-by-call: the source is held as an `object`,
  // whose type names no method.
  Object.assign(o, { m: (): number => 3 } as object);
  check(o.m !== undefined && o.m() === 3, 3);
  check(Opt.s === undefined, 4);
  let sum = 0;
  for (/** The counter. */ let i = 0, j = 2; i < j; i++) {
    sum += i;
  }
  check(sum === 1, 5);
  const s: Shape = new Rect();
  check(s.area({ w: 2, h: 3 }) === 6, 6);
  console.log(Color.Blue + s.area({ w: 2, h: 3 }) + sum + 4);
  return failed;
}
