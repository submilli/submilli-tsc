// result: 0
// A script's own enums: number and string enums, auto-numbered and
// computed constant members, a `const enum`, their members read as
// values, compared, added, passed to functions, returned and printed.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum Color {
  Red,
  Green = 5,
  Blue,
  Mask = 1 << 3,
}
enum Dir {
  Up = "U",
  Down = "D",
}
const enum Size {
  Small = 1,
  Large = 10,
}
function id<T>(x: T): T {
  return x;
}
function next(c: Color): number {
  return c + 1;
}
function name(d: Dir): string {
  return d;
}
function add(c: Color): number {
  return c + Color.Blue;
}
function pick(): Color {
  return Color.Blue;
}
function main(): number {
  check(Color.Red === 0, 1);
  check(Color.Green === 5, 2);
  check(Color.Blue === 6, 3);
  check(Color.Mask === 8, 4);
  check(next(Color.Green) === 6, 5);
  check(pick() === Color.Blue, 6);
  check(Dir.Up === "U", 7);
  check(name(Dir.Down) === "D", 8);
  check(Size.Large - Size.Small === 9, 9);
  check(id(Color.Mask) === 8, 10);
  check(id<Dir>(Dir.Up) === "U", 11);
  check(String(Color.Blue) === "6", 12);
  check(JSON.stringify(Dir.Down) === "\"D\"", 13);
  check(add(Color.Green) === 11, 14);
  return failed;
}
