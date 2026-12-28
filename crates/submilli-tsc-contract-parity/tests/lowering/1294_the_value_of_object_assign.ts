// result: 0
// `Object.assign` read as a value: an overload set of a rest signature
// (CD-035, I-909).

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

class Point {
  x = 1;
}

function main(): string {
  const assign = Object.assign;
  check(1, assign === Object.assign);
  const target = { a: 1 };
  const result = assign(target, { b: 2 });
  check(2, (result as unknown) === target && result.a === 1 && result.b === 2);
  check(3, JSON.stringify(assign({ a: 1 }, { b: 2 }, { c: 3 })) === '{"a":1,"b":2,"c":3}');
  check(4, JSON.stringify(assign({ a: 1 }, { a: 2 }, { b: 1 }, { c: 1 }, { d: 4 })) === '{"a":2,"b":1,"c":1,"d":4}');
  const sources = [{ a: 2 }, { a: 3 }];
  check(5, JSON.stringify(assign({ a: 1 }, ...sources)) === '{"a":3}');
  // A primitive source has no field to copy, a string's characters aside.
  check(6, JSON.stringify(assign({ a: 1 }, 5)) === '{"a":1}');
  check(7, JSON.stringify(assign({ a: 1 }, undefined)) === '{"a":1}');
  const plain: (to: { a: number }, by: { b: number }) => { a: number; b: number } = Object.assign;
  check(8, plain({ a: 1 }, { b: 2 }).b === 2);
  const own: (to: { a: number }, by: Point) => { a: number; x: number } = Object.assign;
  check(10, own({ a: 1 }, new Point()).x === 1);
  const point = assign(new Point(), { x: 5 });
  check(9, point.x === 5 && point instanceof Point);
  return String(failed);
}
