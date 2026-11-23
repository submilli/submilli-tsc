// result: 0
// Patterns as parameters (INT-057): of a function, a nested function, an
// arrow and a function expression, with defaults inside and a defaulted
// pattern, a later parameter's default reading a pattern's name, in the
// order JavaScript binds them, a rest of a tuple's pattern, and closures
// in callbacks (`map`, `reduce`) and captured per call.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function area({ w, h }: { w: number; h: number }): number {
  return w * h;
}
function sum([a, b]: [number, number], { c = 10 }: { c?: number } = {}): number {
  return a + b + c;
}
let order = "";
function note(s: string): number {
  order += s;
  return s.length;
}
function ordered({ p = note("p") }: { p?: number }, q: number = note("qq") + p): number {
  return p + q;
}
function nested(): number {
  function inner({ x, y = x * 2 }: { x: number; y?: number }, [z]: number[]): number {
    return x + y + z;
  }
  return inner({ x: 1 }, [3]) + inner({ x: 1, y: 1 }, [0]);
}
function callbacks(): string {
  const pairs: [string, number][] = [["a", 1], ["b", 2]];
  const joined = pairs.map(([k, v]) => k + v).join(",");
  const points = [{ x: 1, y: 2 }, { x: 3, y: 4 }];
  const total = points.reduce((acc, { x, y }) => acc + x * y, 0);
  const named = function ({ s }: { s: string }): string {
    return s + "!";
  };
  return `${joined}|${total}|${named({ s: "hi" })}`;
}
function rests([first, ...others]: [number, number, number]): number {
  return first * 100 + others.length * 10 + others[1];
}
function captured(): number {
  const fs: (() => number)[] = [];
  const add = ({ n }: { n: number }): void => {
    fs.push(() => n);
  };
  add({ n: 1 });
  add({ n: 2 });
  return fs[0]() * 10 + fs[1]();
}
function written({ n }: { n: number }): number {
  n = n + 1;
  return n;
}
function main(): number {
  check(area({ w: 2, h: 3 }) === 6, 1);
  check(sum([1, 2]) === 13 && sum([1, 2], { c: 5 }) === 8 && sum([1, 2], {}) === 13, 2);
  check(ordered({}) === 1 + 3, 3);
  check(order === "pqq", 4);
  check(ordered({ p: 5 }, 1) === 6 && order === "pqq", 5);
  check(nested() === 1 + 2 + 3 + 1 + 1 + 0, 6);
  check(callbacks() === "a1,b2|14|hi!", 7);
  check(rests([1, 2, 3]) === 123, 8);
  check(captured() === 12, 9);
  check(written({ n: 1 }) === 2, 10);
  return failed;
}
