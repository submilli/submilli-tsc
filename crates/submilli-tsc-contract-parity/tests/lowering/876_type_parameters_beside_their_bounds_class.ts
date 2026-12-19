// result: 0
// A union of a type parameter's value whose bound is a class's instance
// and the class itself (`T | Set<string>` of a `T extends Set<number>`, a
// built-in class since INT-123's re-pin, and a script class): each value
// is the class's instance, tested by the class, its member read and
// written through the class (review round 3). Beside an object type, the
// class's values are told apart from the objects by the class's test;
// beside another type parameter of the same bound, one group.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function sizes<T extends Set<number>>(m: T | Set<string>): number {
  return m.size;
}
function same<T extends Set<number>>(m: T | Set<number>): number {
  const { size } = m;
  return size + (m?.size ?? -1) + m["size"];
}
function view<T extends ReadonlySet<number>>(m: T | Set<number>): boolean {
  return m.has(1);
}
function got<T extends Map<string, number>>(m: T | Map<string, number>): number {
  return m.get("a") ?? 0;
}
// (PRF-021, D-935) union-member-write: `last` and `write` write the member
// through the value held at the class (O-25 rejects a write through the
// union); the reads are still the union's.
function last<T extends RegExp>(m: T | RegExp): number {
  const r: RegExp = m;
  r.lastIndex = 3;
  r.lastIndex += 1;
  return m.lastIndex;
}
function hours<T extends Temporal.Duration>(d: T | Temporal.Duration): number {
  return d.hours;
}
class D {
  size = 5;
}
function own<T extends D>(m: T | D): number {
  return m.size;
}
class B<X> {
  n = 0;
}
function write<T extends B<number>>(m: T | B<string>): number {
  const b: B<unknown> = m;
  b.n = 2;
  return m.n;
}
function object<T extends Set<number>>(m: T | { size: number }): number {
  return m.size;
}
function two<T extends Set<number>, U extends Set<number>>(m: T | U): number {
  return m.size;
}
function main(): number {
  check(sizes(new Set<number>([1, 2])) === 2, 1);
  check(sizes(new Set<string>(["a"])) === 1, 2);
  check(same(new Set<number>([1])) === 3, 3);
  check(view(new Set<number>([1])) && !view(new Set<number>()), 4);
  check(got(new Map<string, number>([["a", 4]])) === 4, 5);
  check(last(/a/g) === 4, 6);
  check(hours(Temporal.Duration.from({ hours: 3 })) === 3, 7);
  check(own(new D()) === 5, 8);
  check(write(new B<number>()) === 2 && write(new B<string>()) === 2, 9);
  check(object({ size: 6 }) === 6 && object(new Set<number>([1])) === 1, 10);
  check(two<Set<number>, Set<number>>(new Set<number>([1, 2, 3])) === 3, 11);
  return failed;
}
