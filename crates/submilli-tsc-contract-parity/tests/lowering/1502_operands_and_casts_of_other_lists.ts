// result: 0
// A `??` or a `||` of two object types whose lists have other elements, and a
// cast of such a union's value to one of them (INT-594, I-3387). Each line of
// `checks` is a check that the value is JavaScript's.
interface RX { items: string[]; c: boolean }
interface RY { items: number[]; c: boolean }
type AX = { items: string[][]; c: boolean };
type AY = { items: readonly { n: number }[]; c: boolean };
class CX { items: string[] = ["a"]; }
class CY { items: number[] = [1, 2]; }
interface Page<T> { items: T[]; c: boolean; next: string | null }
interface Issue { issue: { n: number; labels: string[] }; repo: { name: string } }
interface Pull { pull: { n: number; files: number[] }; repo: { name: string } }

const rx: RX = { items: ["a"], c: true };
const ry: RY = { items: [1, 2], c: false };
const none: RX | null = null;

function coalesce(l: RX | null, r: RY) { const page = l ?? r; return String(page.c) + page.items.length; }
function or(l: RX | undefined, r: RY) { const page = l || r; return String(page.c) + page.items.length; }
function direct(l: RX | null, r: RY | null) { return (l ?? r!).items.length; }
function aliases(l: AX | null, r: AY) { return JSON.stringify((l ?? r).items); }
function classes(l: CX | null, r: CY) { return (l ?? r).items.join(); }
function member(o: { m?: RX }, r: RY) { return (o.m ?? r).c; }
function found(m: Map<string, RX>, r: RY) { return (m.get("k") || r).items.length; }
function element(xs: RX[], r: RY) { const page = xs[3] ?? r; return page.c; }
function chain(l: RX | null, r: RY | null, z: Page<boolean>) { const page = l ?? r ?? z; return page.items.length; }
function nested(l: RX | null, r: RY | null, z: Page<boolean>) { const page = l ?? (r ?? z); return page.items.length; }
function instances(l: Page<string> | null, r: Page<number>) { const p = l ?? r; return `${p.items.length}${p.c}`; }
function apart(l: RX | null, r: RY) { const { items, c } = l ?? r; return `${items.length}${c}`; }
function chosen(k: boolean, l: RX, r: RY) { const { items: [x] } = k ? l : r; return typeof x; }
function narrowed(l: RX | null, r: RY) {
  const page = l ?? r;
  return page === r ? r.items[0] + 1 : 0;
}

function issues(): Page<Issue> { return { items: [{ issue: { n: 1, labels: ["x"] }, repo: { name: "p" } }], c: true, next: null }; }
function pulls(): Page<Pull> { return { items: [{ pull: { n: 2, files: [7] }, repo: { name: "q" } }], c: true, next: null }; }
function paging(): string {
  let out = "";
  for (const isPull of [false, true]) {
    const p = isPull ? pulls() : null;
    const i = isPull ? null : issues();
    const page = p ?? i!;
    if (!page.c || page.next !== null) throw new Error("incomplete");
    for (const hit of page.items) out += hit.repo.name;
  }
  return out;
}
function casts(): string {
  let out = "";
  for (const kind of ["issue", "pull"]) {
    const page = kind === "issue" ? issues() : pulls();
    for (const hit of page.items) {
      const it = kind === "issue"
        ? (hit as { issue: { n: number } }).issue
        : (hit as { pull: { n: number }; repo: { name: string } }).pull;
      out += `${hit.repo.name}${it.n}`;
    }
    if (kind === "pull") out += (page as ReturnType<typeof pulls>).items[0].pull.files.join();
  }
  return out;
}
function wrong(): string {
  const h: Issue | Pull = issues().items[0];
  const held: Issue | Pull = [h, pulls().items[0]][0];
  try { return String((held as Pull).pull.n); } catch (error) { return error instanceof TypeError ? "TypeError" : "?"; }
}
function beside(h: Page<string> | RY): number { return (h as RY).items.length; }

function main(): number {
  const checks: [unknown, unknown][] = [
    [coalesce(null, ry), "false2"], [coalesce(rx, ry), "true1"],
    [or(undefined, ry), "false2"], [or(rx, ry), "true1"],
    [direct(none, ry), 2], [direct(rx, null), 1],
    [aliases(null, { items: [{ n: 1 }], c: true }), '[{"n":1}]'], [aliases({ items: [["q"]], c: true }, { items: [], c: true }), '[["q"]]'],
    [classes(null, new CY()), "1,2"], [classes(new CX(), new CY()), "a"],
    [member({}, ry), false], [member({ m: rx }, ry), true],
    [found(new Map(), ry), 2], [found(new Map([["k", rx]]), ry), 1],
    [element([rx], ry), false],
    [chain(null, null, { items: [true, true, true], c: true, next: null }), 3], [chain(null, ry, { items: [], c: true, next: null }), 2],
    [nested(null, null, { items: [true, true, true], c: true, next: null }), 3], [nested(rx, ry, { items: [], c: true, next: null }), 1],
    [instances(null, { items: [1], c: true, next: null }), "1true"], [instances({ items: ["a", "b"], c: false, next: null }, { items: [], c: true, next: null }), "2false"],
    [apart(null, ry), "2false"], [apart(rx, ry), "1true"],
    [chosen(true, rx, ry), "string"], [chosen(false, rx, ry), "number"],
    [narrowed(null, ry), 2], [narrowed(rx, ry), 0],
    [paging(), "pq"], [casts(), "p1q27"], [wrong(), "TypeError"], [beside(ry), 2],
  ];
  let failed = 0;
  checks.forEach(([got, want], at) => { if (got !== want && failed === 0) failed = at + 1; });
  return failed;
}
