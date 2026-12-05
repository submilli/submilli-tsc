// result: 0
// A union that holds an alias of a built-in class (`type MyQ = Map<…>`,
// a generic alias, `submilli:url`'s `Query`) or a read-only view of one
// beside the class itself (`ReadonlySet<T> | Set<T>`, at other type
// arguments too) or beside another object type (INT-123's review, round
// 2): each is the class's instance, tested by the class, its member read
// through the class.
import type { Query } from "submilli:url";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type MyQ = Map<string, string>;
type M<V> = Map<string, V>;
interface Q {
  size: number;
}
function plain(u: MyQ | Q): number {
  return u.size;
}
function withSet(u: MyQ | Set<string>): number {
  return u.size;
}
function destructured(u: MyQ | Q): number {
  const { size } = u;
  return size + u["size"];
}
function generic(u: M<number> | Q): number {
  return u.size;
}
function looped(us: (MyQ | Set<string>)[]): number {
  let n = 0;
  for (const u of us) {
    n += u.size;
  }
  return n;
}
function has(u: MyQ | Set<string>): boolean {
  return u.has("a");
}
function query(u: Query | Q): number {
  return u.size;
}
function viewOfSet(m: ReadonlySet<number> | Set<number>): number {
  return m.size;
}
function viewOfMap(m: ReadonlyMap<string, number> | Map<string, number>): number {
  return m.size + (m.get("a") ?? 0) + (m.has("a") ? 10 : 0);
}
function bound<T extends ReadonlySet<number> | Set<number>>(m: T): number {
  const s = "size" as const;
  return m.size + m[s];
}
function twoMaps(m: ReadonlyMap<string, number> | Map<string, string>): number {
  return m.size;
}
function twoSets(m: ReadonlySet<number> | ReadonlySet<string>): number {
  return m.size;
}
function main(): number {
  const q = new Map<string, string>([["a", "b"]]);
  check(plain(q) === 1, 1);
  check(plain({ size: 4 }) === 4, 2);
  check(withSet(new Set<string>(["a", "b"])) === 2, 3);
  check(withSet(q) === 1, 4);
  check(destructured({ size: 4 }) === 8, 5);
  check(destructured(q) === 2, 6);
  check(generic(new Map<string, number>([["x", 1]])) === 1, 7);
  check(generic({ size: 3 }) === 3, 8);
  check(looped([q, new Set<string>(["a", "b", "c"])]) === 4, 9);
  check(has(q) && !has(new Set<string>(["b"])), 10);
  const parsed: Query = new Map<string, string>([["k", "v"], ["l", "w"]]);
  check(query(parsed) === 2 && query({ size: 5 }) === 5, 11);
  check(viewOfSet(new Set<number>([1, 2])) === 2, 12);
  const ro: ReadonlySet<number> = new Set<number>([1]);
  check(viewOfSet(ro) === 1, 13);
  check(viewOfMap(new Map<string, number>([["a", 2]])) === 13, 14);
  check(bound(new Set<number>([7])) === 2, 15);
  check(twoMaps(new Map<string, string>([["a", "b"]])) === 1, 16);
  check(twoMaps(new Map<string, number>()) === 0, 17);
  check(twoSets(new Set<string>(["a", "b"])) === 2, 18);
  return failed;
}
