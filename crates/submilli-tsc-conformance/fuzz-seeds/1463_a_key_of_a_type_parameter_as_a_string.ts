// result: a=1&bc=x BCx a1;bcx; 2sbc a,bca,bca  |bc   true s2 n5 a1 bc 3 a false true
// A key of a type parameter holds no `symbol` a program could give it, so its
// reads, tests and casts are those of `string | number` (INT-461, D-1861).
function pick<T, K extends keyof T>(o: T, ks: K[]): string { return ks.map((k) => `${k as string}=${String(o[k])}`).join("&"); }
function label<T>(o: T, k: keyof T): string { const name = k as string; return name.toUpperCase() + String(o[k]); }
class Store<T extends object> { constructor(private o: T) {} dump(): string { let s = ""; for (const k in this.o) { s += (k as string) + String(this.o[k]) + ";"; } return s; } key(k: keyof T): string { return (k as string).length + (typeof k === "string" ? "s" + k : "n"); } }
interface Col<T> { key: keyof T; w: number }
function head<T>(cols: Col<T>[]): string { return cols.map((c) => c.key as string).join() + cols.map((c) => String(c.key)).join() + cols.map((c) => (c.key as string).padEnd(c.w)).join("|"); }
function same<T>(a: keyof T, b: string): boolean { return a === b; }
function num<T>(k: keyof T): string { return typeof k === "number" ? "n" + (k + 1) : typeof k === "string" ? "s" + k.length : "?"; }
function split<T, K extends keyof T>(o: T, k: K): string { return (k as string) + String(o[k]); }
function either<T>(k: keyof T): string | number { const y = k as string | number; return y; }
function test<T>(k: keyof T): string { return typeof k === "symbol" ? "y" : k.toString(); }
function long<T>(k: keyof T): boolean { const x = k; return typeof x === "string" && x.length > 1; }
function main(): string {
  const o = { a: 1, bc: "x" };
  return [pick(o, ["a", "bc"]), label(o, "bc"), new Store(o).dump(), new Store(o).key("bc"), head<typeof o>([{ key: "a", w: 3 }, { key: "bc", w: 4 }]), same<typeof o>("a", "a"), num<typeof o>("bc"), num<number[]>(4), split(o, "a"), either<typeof o>("bc"), either<number[]>(3), test<typeof o>("a"), long<typeof o>("a"), long<typeof o>("bc")].join(" ");
}
