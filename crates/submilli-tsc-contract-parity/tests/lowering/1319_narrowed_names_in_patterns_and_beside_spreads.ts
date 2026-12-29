// result: a-/a-/b/2,///0,at,a,z,ababm-,true,a-,d-
// A name that a test narrowed has the type it had before where a pattern's
// target takes it, beside a later spread, in a spread of either of two literals,
// and at a place of each of its two types in one value (row
// `narrowed-reference-own-type`, O-435; I-1831, PRF-159).
type Cell = string | null;
function isFull(row: Cell[]): row is string[] {
  return row.every((c) => c !== null);
}
function show(row: Cell[]): string {
  return row.map((c) => c ?? "-").join("");
}
function mk(): string[] {
  return ["m"];
}
function patterns(row: Cell[]): string {
  let x: Cell[] = [];
  let y: Cell[] = [];
  let z: Cell[] = [];
  let turns = 0;
  if (isFull(row)) {
    [x] = [row];
    ({ cells: y } = { cells: row });
    for (z of [row, ["b"]]) {
      turns += z.length;
    }
    x.push(null);
  }
  return show(x) + "/" + show(y) + "/" + show(z) + "/" + String(turns);
}
function defaulted(row: Cell[], q: boolean): string {
  let x: Cell[] = [];
  if (isFull(row)) {
    [x = ["d"]] = [q ? row : undefined];
    x.push(null);
  }
  return show(x);
}
function beside(row: Cell[], b: { tag?: string }): { cells: Cell[]; tag?: string } | null {
  return isFull(row) ? { cells: row, ...b } : null;
}
function either(row: Cell[], q: boolean): { cells: Cell[] } | null {
  return isFull(row) ? { ...(q ? { cells: row } : { cells: ["z"] }) } : null;
}
function two(row: Cell[]): { a: Cell[]; b: string[]; l: Cell[] } | null {
  return isFull(row) ? { a: row, b: row, l: mk() } : null;
}
function main(): string {
  const spread = beside(["a"], { tag: "t" });
  const first = either(["a"], true);
  const second = either(["a"], false);
  const both = two(["a", "b"]);
  both?.l.push(null);
  return [
    patterns(["a"]),
    patterns([null]),
    spread === null ? "null" : show(spread.cells) + (spread.tag ?? "no"),
    first === null ? "null" : show(first.cells),
    second === null ? "null" : show(second.cells),
    both === null ? "null" : show(both.a) + both.b.join("") + show(both.l),
    String(beside([null], {}) === null),
    defaulted(["a"], true),
    defaulted(["a"], false),
  ].join(",");
}
