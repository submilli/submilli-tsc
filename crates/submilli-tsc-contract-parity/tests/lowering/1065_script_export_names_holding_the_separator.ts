// result: 0
// A script's exported names that hold `#` or `%` (INT-137, I-650): each its
// own beside the static, the closure cache, the instance member and the
// function of an intrinsic read as a value whose name it reads like.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
export class C {
  static made: number = 1;
  static m(): number {
    return 2;
  }
  m(): number {
    return 3;
  }
}
export function a(): number {
  return 4;
}
function f(): number {
  return 5;
}
let made = 6;
const plain = 7;
interface Point {
  x: number;
}
enum Level {
  Low = 8,
}
export {
  f as "C#static#m",
  made as "C#static#made",
  f as "C#m",
  f as "a#<closure>",
  f as "#assert",
  f as "#JSON.parse",
  plain as "x#y",
  plain as "x%23y",
  f as "#",
  Point as "P#Q",
  Level as "L#M",
  C as "D#static#m",
};
function main(): number {
  check(C.m() === 2 && new C().m() === 3 && C.made === 1, 1);
  const held = a;
  const mine = f;
  check(held() === 4 && mine() === 5, 2);
  made = made + 1;
  check(made === 7 && C.made === 1 && plain === 7, 3);
  const sure: (condition: boolean, message?: string) => void = assert;
  sure(true, "fails");
  const parse: (text: string) => unknown = JSON.parse;
  check(parse("9") === 9, 4);
  const p: Point = { x: 1 };
  check(p.x + Level.Low === 9, 5);
  return failed;
}
