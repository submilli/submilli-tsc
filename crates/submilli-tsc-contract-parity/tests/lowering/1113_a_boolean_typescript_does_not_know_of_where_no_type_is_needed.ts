// result: 0
// An operator beside a `!found` that TypeScript types `true` past the
// callback that sets `found`: one whose value goes nowhere is JavaScript's,
// and so is one beside a constant, an `unknown`, or an element or a property
// that may hold no value (PRF-034, rounds 2 and 3).
type Item = { name: string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function discarded(xs: number[], c: boolean): void {
  let found = false;
  xs.forEach(() => {
    found = true;
  });
  const out: string[] = [];
  const log = (text: string): void => {
    out.push(text);
  };
  !found && log("a");
  !found || log("b");
  void (!found && log("c"));
  c ? log("d") : !found && log("e");
  for (let i = 0; i < 2; !found && log("f"), i++) {
    log("g");
  }
  (!found && log("h"), log("i"));
  const o: { a?: number | null } = {};
  !found || (o.a ??= xs[5]);
  const seen = !found;
  seen && log("j");
  if (c ? (log("k"), !found && xs.length) : c) {
    log("l");
  }
  check(out.join(""), "bdggik", 1);
}
function constants(u: unknown, n: number): void {
  const strict = true;
  const off = false;
  check(!strict && u, false, 10);
  check(strict || u, true, 11);
  check(off && u, false, 12);
  check(strict && n, 3, 13);
  check((off && n) || "z", "z", 14);
}
function unknowns(xs: number[], u: unknown): void {
  let found = false;
  xs.forEach(() => {
    found = true;
  });
  check(!found && u, false, 20);
  const other = (): unknown => {
    let late = false;
    xs.forEach(() => {
      late = true;
    });
    return !late || u;
  };
  check(other(), u, 21);
  check((!found || u) ? 1 : 2, 1, 22);
}
function missing(items: Item[], ns: number[]): void {
  let found = false;
  let bad = true;
  [1].forEach(() => {
    found = true;
    bad = false;
  });
  const on = true;
  const first = items[0] ?? null;
  check(first ?? "none", "none", 30);
  check(first || "none", "none", 31);
  check(!found && (items[0] ?? null), false, 32);
  check(!found && first, false, 33);
  const both = first && !found;
  check(both, null, 34);
  check(!found && ns[0], false, 35);
  check((!found && ns[3]) || 5, 5, 36);
  check(ns[3] ?? on, true, 37);
  check(ns[3] ?? !bad, true, 38);
  check(ns[0] ?? !bad, 7, 39);
  let late = items[0] ?? null;
  late ??= { name: "z" };
  check(late.name, "z", 40);
}
function conditions(items: Item[], ns: number[], c: boolean, u: unknown): void {
  let found = false;
  [1].forEach(() => {
    found = true;
  });
  const held = { first: items[0] ?? null };
  check(held.first || c ? 1 : 2, 1, 70);
  check((held.first ?? "z") ? 1 : 2, 1, 71);
  check((c ? held.first || ns[5] : "s") ? 1 : 2, 2, 72);
  check((c ? ns[5] : !found && 5) ? 1 : 2, 2, 73);
  check((c ? !found && u : ns[5]) ? 1 : 2, 2, 74);
  check(((!found && u) ?? ns[5]) ? 1 : 2, 2, 75);
  check(((ns[5] && !found) ?? items.length) ? 1 : 2, 2, 76);
  check((false && ns[5]) && "q", false, 77);
  check((true || ns[5]) || "q", true, 78);
}
function optional(text?: string): string {
  return String(text);
}
function slots(texts: string[]): void {
  const on = true;
  check(optional(on && texts[1]), "undefined", 50);
}
function members(items: Item[]): void {
  const held = { first: items[0] ?? null };
  const pick = (): Item | null => items[0] ?? null;
  const inferred = () => items[0] ?? null;
  check(!held.first || items.length > 5 ? 1 : 2, 1, 60);
  check(!pick() || items.length > 5 ? 1 : 2, 1, 61);
  check(!inferred() || items.length > 5 ? 1 : 2, 1, 62);
  if (!items[0] && items.length === 0) {
    return;
  }
  check(1, 2, 63);
}
function main(): number {
  discarded([1], true);
  constants("u", 3);
  unknowns([1], 4);
  missing([], [7]);
  slots(["a"]);
  members([]);
  conditions([], [7], true, 4);
  return failed;
}
