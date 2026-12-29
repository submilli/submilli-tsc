// result: 0
// A name that a test narrowed, given where the type it had before is taken (row
// `narrowed-reference-own-type`, O-435), and a guard to a narrower shape given
// to `filter` and to a function of the program (row
// `guard-constraint-variance`, O-434).
type Cell = string | null;
function render(row: Cell[]): string {
  return row.map((c) => c ?? "-").join("|");
}
function isFull(row: Cell[]): row is string[] {
  return row.every((c) => c !== null);
}
function shown(row: Cell[]): string {
  if (row.every((c) => c !== null)) {
    return "full " + render(row) + row[0].length;
  }
  return "part " + render(row);
}
function kept(table: { readonly row: Cell[] }, rows: Cell[][]): number {
  if (!isFull(table.row)) return 0;
  rows.push(table.row);
  const last: Cell[] = table.row;
  last.push(null);
  return rows[0].length;
}
function wrapped(row: Cell[] | null): { cells: Cell[] } | null {
  return row !== null && isFull(row) ? { cells: row } : null;
}
interface Item {
  v: number | null;
  tag: string;
}
function hasValue(i: Item): i is Item & { v: number } {
  return i.v !== null;
}
function only<S extends Item>(xs: Item[], p: (x: Item) => x is S): S[] {
  const out: S[] = [];
  for (const x of xs) {
    if (p(x)) out.push(x);
  }
  return out;
}
function main(): number {
  if (shown(["ab", "c"]) !== "full ab|c2" || shown(["a", null]) !== "part a|-") return 1;
  if (kept({ row: ["a"] }, []) !== 2 || kept({ row: [null] }, []) !== 0) return 2;
  if (wrapped(["a"])?.cells.length !== 1 || wrapped([null]) !== null || wrapped(null) !== null) return 3;
  const items: Item[] = [{ v: 1.5, tag: "a" }, { v: null, tag: "b" }, { v: 2, tag: "c" }];
  const full = items.filter((i): i is { v: number; tag: string } => i.v !== null);
  if (full.map((f) => f.v.toFixed(1) + f.tag).join() !== "1.5a,2.0c" || full[0] !== items[0]) return 4;
  const found = items.find((i): i is { v: number; tag: string } => i.v !== null);
  if (found?.v.toFixed(1) !== "1.5") return 5;
  if (only(items, (i): i is { v: number; tag: string } => i.v !== null).length !== 2) return 6;
  return only(items, hasValue).reduce((sum, i) => sum + i.v, 0) === 3.5 ? 0 : 7;
}
