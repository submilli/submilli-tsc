// result: 0
// An array pattern of an `Iterable`'s value takes only its own steps of
// the iterator (PRF-012): an endless one too, with nothing between the
// steps, a rest taking the steps left, an assignment's pattern.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let steps = 0;
class Naturals implements Iterable<number> {
  iterator(): Iterator<number> {
    let n = 0;
    return {
      next(): IteratorResult<number> {
        steps += 1;
        n += 1;
        return { done: false, value: n };
      },
    };
  }
}
class Upto implements Iterable<number> {
  limit: number;
  constructor(limit: number) {
    this.limit = limit;
  }
  iterator(): Iterator<number> {
    let n = 0;
    const limit = this.limit;
    return {
      next(): IteratorResult<number> {
        steps += 1;
        if (n >= limit) {
          return { done: true, value: undefined };
        }
        n += 1;
        return { done: false, value: n };
      },
    };
  }
}
function main(): number {
  const endless: Iterable<number> = new Naturals();
  const [a, b] = endless;
  check(a === 1 && b === 2 && steps === 2, 1);
  steps = 0;
  let x = 0;
  let y = 0;
  [x, y] = endless;
  check(x === 1 && y === 2 && steps === 2, 2);
  steps = 0;
  const finite: Iterable<number> = new Upto(4);
  const [first, ...rest] = finite;
  check(first === 1 && rest.length === 3 && rest[2] === 4, 3);
  check(steps === 5, 4);
  steps = 0;
  const [p = 9, q = 8, r = 7] = new Upto(1) as Iterable<number>;
  check(p === 1 && q === 8 && r === 7, 5);
  return failed;
}
