// result: 0
// A `satisfies` and a cast to the operand's own type of a name of the
// global scope or of the script (INT-023): they name what their operand
// names, so a member of a namespace, a constructor and a function read
// through them are the name's own (`(Math as typeof Math).max`), and a
// `satisfies` of a script's function or of an object is its operand.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function inc(x: number): number {
  return x + 1;
}
function main(): number {
  check((Math as typeof Math).max(1, 2) === 2, 1);
  check((JSON satisfies typeof JSON).stringify(1) === "1", 2);
  check((Number as NumberConstructor).MAX_SAFE_INTEGER > 0, 3);
  check((parseInt as typeof parseInt)("12") === 12, 4);
  check((parseInt satisfies (s: string) => number)("4") === 4, 5);
  check((inc as typeof inc)(1) === 2, 6);
  check((inc satisfies (x: number) => number)(2) === 3, 7);
  // (`Map` is a class since SUB-489, INT-123, with no `MapConstructor`
  // value: `RegExp`'s constructor value instead.)
  check(new (RegExp satisfies RegExpConstructor)("a").source === "a", 8);
  const o = { p: 2, m(): number { return 3; } };
  check((o satisfies { p: number }).p === 2, 9);
  check((o satisfies { m(): number }).m() === 3, 10);
  const xs = [1, 2];
  check((xs satisfies number[]).map((x) => x * 2)[1] === 4, 11);
  check([...(xs satisfies number[])].length === 2, 12);
  return failed;
}
