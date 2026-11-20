// result: 0
// Generic closures (INT-038): a generic arrow function, function
// expression and nested function, each a `Closure` with its own type
// parameters, called at the type arguments of each call; one inside a
// generic function, using the function's type parameter; a generic
// closure inside a generic closure; an unannotated function literal at a
// generic type, which takes the type's type parameters.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function outer<T>(x: T): T {
  const keep = <U>(u: U, t: T): T => {
    const same: U = u;
    return same === u ? t : t;
  };
  return keep("ignored", x);
}
const top = <T>(x: T): T => x;
const ctx: <T>(x: T) => T = (x) => x;
function main(): number {
  const arrow = <T>(x: T): T => x;
  check(arrow(1) === 1, 1);
  check(arrow<string>("s") === "s", 2);
  const expr = function <T>(x: T): T {
    return x;
  };
  check(expr<number>(3) === 3, 3);
  function nested<T>(x: T): T[] {
    return [x, x];
  }
  check(nested(4).length === 2, 4);
  check(outer(5) === 5, 5);
  const twoLevels = <A>(a: A) => {
    const inner = <B>(b: B): [A, B] => [a, b];
    return inner(6);
  };
  const made = twoLevels("a");
  check(made[0] === "a" && made[1] === 6, 6);
  check(top(7) === 7, 7);
  check(ctx(8) === 8, 8);
  check(ctx<string>("c") === "c", 9);
  const later = nested;
  check(later<boolean>(true)[1], 10);
  return failed;
}
