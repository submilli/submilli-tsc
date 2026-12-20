// result: 0
// console: 56
// Documented signatures whose parameters are patterns (INT-118, D-664
// (7)): an interface's method and call signature take a destructured
// parameter, a class and a literal implement them, and a closure reads
// a documented local declared after it; a documented static method runs
// as its function. (A write of it, which held it in a field, is a
// method's, rejected since: PRF-024, D-949, row `method-slot-write`.)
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
/** A shape with a method of a pattern's parameter. */
interface Q {
  /**
   * Reads `a` of its argument.
   *
   * @param o The argument.
   * @param list The list.
   * @returns A number of `a`.
   */
  m({ a }: { a: number }, [b]: number[]): number;
}
/** A callable of a pattern's parameter. */
interface F {
  /**
   * Adds the pair.
   *
   * @param p The pair.
   * @returns The sum.
   */
  ({ x, y }: { x: number; y: number }): number;
}
/** A class that implements `Q`. */
class K implements Q {
  /**
   * Ten times `a`, plus `b`.
   *
   * @param o The argument.
   * @param b The list.
   * @returns The number.
   */
  m({ a }: { a: number }, [b]: number[]): number {
    return a * 10 + b;
  }
  /**
   * The static one.
   *
   * @returns One.
   */
  static s(): number {
    return 1;
  }
}
/**
 * Calls `q`'s method.
 *
 * @param q The shape.
 * @returns What its method gives.
 */
function use(q: Q): number {
  return q.m({ a: 4 }, [2]);
}
/**
 * Calls `f`.
 *
 * @param f The callable.
 * @returns What it gives.
 */
function call(f: F): number {
  return f({ x: 3, y: 4 });
}
/**
 * The entry point.
 *
 * @returns The first failing check, or 0.
 */
function main(): number {
  const lit: Q = {
    m: (o: { a: number }, list: number[]): number => o.a + list.length,
  };
  check(use(new K()) === 42, 1);
  check(use(lit) === 5, 2);
  const add: F = ({ x, y }) => x + y;
  check(call(add) === 7, 3);
  const read = (): number => later;
  /** Read ahead by `read`. */
  const later = 5;
  check(read() === 5, 4);
  check(K.s() === 1, 5);
  console.log(use(new K()) + call(add) + read() + K.s() + 1);
  return failed;
}
