// result: 0
// A value of the script whose type takes the declarations of a namespace's
// function or of an intrinsic (`Pick<typeof Math, "abs">`, `typeof JSON`)
// holds its own functions, called and read as values (INT-052); a method
// read off the prototypes of two interfaces, or one of optional and rest
// parameters, only tested, is a function.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function parsed(j: typeof JSON): unknown {
  const p = j.parse;
  return p("3");
}
function has(u: Map<string, number> | Set<string>): boolean {
  return typeof u.has === "function" && !u.has === false;
}
function main(): number {
  const m: Pick<typeof Math, "abs"> = { abs: (x: number) => x * 2 };
  const f = m.abs;
  check(m.abs(3) === 6, 1);
  check(f(4) === 8, 2);
  check(m["abs"](5) === 10, 3);
  check(typeof m.abs === "function", 4);
  check(Math.abs(-3) === 3, 5);
  const j: typeof JSON = {
    parse: (text: string): unknown => 7,
    stringify: (value: unknown): string => "s",
  };
  check(j.parse("2") === 7, 6);
  check(parsed(j) === 7, 7);
  check(j.stringify(1) === "s", 8);
  check(JSON.stringify(1) === "1", 9);
  check(has(new Map<string, number>()) && has(new Set<string>()), 10);
  const xs = [1, 2];
  check(typeof xs.splice === "function", 11);
  return failed;
}
