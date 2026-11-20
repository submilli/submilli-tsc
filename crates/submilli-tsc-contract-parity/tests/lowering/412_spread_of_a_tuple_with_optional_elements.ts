// result: 0
// A spread of a tuple with optional elements into fixed parameters
// (INT-044, row `call-spread-optional-tuple`, SUB-2144): the positions
// the arguments after it fill are the run time's, as JavaScript gives
// them, so the next argument lands where the tuple ends.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function f(a: number, b?: string, c?: string): string {
  return String(a) + "/" + String(b) + "/" + String(c);
}
function g(a?: number, b?: number, ...rest: (number | undefined)[]): number {
  return (a ?? 0) + (b ?? 0) * 10 + rest.length * 100;
}
function main(): number {
  const short: [number, string?] = [1];
  const long: [number, string?] = [1, "s"];
  check(f(...short, "x") === "1/x/undefined", 1);
  check(f(...long, "x") === "1/s/x", 2);
  check(f(...short) === "1/undefined/undefined", 3);
  const o: [number?, number?] = [];
  check(g(...o, 5, 6, 7) === 165, 4);
  const p: [number?, number?] = [1];
  check(g(...p, 5, 6, 7) === 251, 5);
  check(g(...[1, 2], ...o, 3) === 121, 6);
  return failed;
}
