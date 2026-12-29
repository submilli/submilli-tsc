// result: 14,4,14,1,2,4,1,14,4
// A guard to a narrower writable shape where a function or a class gives back a
// place of it that its body makes at each call and keeps nowhere (row
// `guard-constraint-variance`, O-434; I-1829, PRF-159): what the caller adds is
// in its own list alone.
interface Item {
  v: number | null;
  tag: string;
}
interface Full {
  v: number;
  tag: string;
}
const isFull = (i: Item): i is Full => i.v !== null;
function only<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] {
  return (xs) => xs.filter(p);
}
function part<S extends Item>(p: (x: Item) => x is S): { run(xs: Item[]): { yes: S[]; no: Item[] } } {
  return {
    run(xs) {
      const yes: S[] = [];
      const no: Item[] = [];
      for (const x of xs) {
        if (p(x)) {
          yes.push(x);
        } else {
          no.push(x);
        }
      }
      return { yes, no };
    },
  };
}
function first<S extends Item>(xs: Item[], p: (x: Item) => x is S): { first: () => S | null } {
  return { first: () => xs.find(p) ?? null };
}
function named<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => { all: S[] } {
  return (xs) => {
    const byTag = new Map<string, S>();
    for (const x of xs) {
      if (p(x)) byTag.set(x.tag, x);
    }
    const out: S[] = [];
    const again = out;
    for (const s of byTag.values()) again.push(s);
    const both = { all: out };
    return both;
  };
}
class Kept<S extends Item> {
  private readonly kept: S[] = [];
  constructor(xs: Item[], p: (x: Item) => x is S) {
    for (const x of xs) {
      if (p(x)) this.kept.push(x);
    }
  }
  all(): S[] {
    return [...this.kept];
  }
  count(): number {
    return this.kept.length;
  }
}
function sum(xs: Full[]): number {
  let n = 0;
  for (const x of xs) n += x.v;
  return n;
}
function main(): string {
  const items: Item[] = [
    { v: 1, tag: "a" },
    { v: null, tag: "b" },
    { v: 3, tag: "c" },
  ];
  const added: Full = { v: 10, tag: "z" };
  const pick = only(isFull);
  const one = pick(items);
  one.push(added);
  const again = pick(items);
  const parts = part(isFull).run(items);
  parts.yes.push(added);
  const kept = new Kept(items, isFull);
  kept.all().push(added);
  const lists = named(isFull);
  const second = lists(items);
  second.all.push(added);
  const head = first(items, isFull).first();
  return [sum(one), sum(again), sum(parts.yes), parts.no.length, kept.count(), sum(kept.all()), head === null ? -1 : head.v, sum(second.all), sum(lists(items).all)].join(",");
}
