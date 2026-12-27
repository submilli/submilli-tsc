// result: 0
// `Record` types whose key rests on a type parameter (feature
// `record-keys`, O-46, PRF-007), on by default: read and written by a key
// of the parameter, built from the keys a call gives, `Partial`, through an
// alias, an interface and a class; and `Record`s of an enum's, a template
// pattern's and a number's keys (row `record-key-normalization`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function get<K extends string, V>(record: Record<K, V>, key: K): V {
  return record[key];
}
function set<K extends string>(record: Record<K, number>, key: K): void {
  record[key] = 7;
}
function build<K extends string>(keys: readonly K[]): Partial<Record<K, number>> {
  const record: Partial<Record<K, number>> = {};
  for (const key of keys) {
    record[key] = key.length;
  }
  return record;
}
function group<T, K extends string | number>(xs: T[], of: (x: T) => K): Partial<Record<K, T[]>> {
  const groups: Partial<Record<K, T[]>> = {};
  for (const x of xs) {
    const key = of(x);
    const known = groups[key] ?? [];
    known.push(x);
    groups[key] = known;
  }
  return groups;
}
type Counts<K extends string> = Record<K, number>;
function total<K extends string>(counts: Counts<K>, keys: readonly K[]): number {
  let sum = 0;
  for (const key of keys) {
    sum += counts[key];
  }
  return sum;
}
interface Held<K extends string> {
  record: Record<K, number>;
}
class Table<K extends string> {
  constructor(readonly record: Record<K, number>) {}
  get(key: K): number {
    return this.record[key];
  }
}
enum Color {
  Red = "red",
  Blue = "blue",
}
function main(): number {
  const pair: Record<"a" | "b", number> = { a: 1, b: 2 };
  check(get(pair, "b") === 2, 1);
  set(pair, "b");
  check(pair.b === 7 && get(pair, "a") === 1, 2);
  const built = build(["x", "yy"]);
  check(built.x === 1 && built.yy === 2, 3);
  const groups = group([1, 2, 3], (n) => (n % 2 === 0 ? "even" : "odd"));
  check(groups.even?.length === 1 && groups.odd?.length === 2, 4);
  const counts: Counts<"n"> = { n: 4 };
  const held: Held<"n"> = { record: counts };
  check(held.record.n === 4 && new Table<"n">(counts).get("n") === 4, 5);
  const colors: Record<Color, number> = { [Color.Red]: 1, blue: 2 };
  check(colors[Color.Red] + colors.blue === 3, 6);
  const patterns: Record<`x-${string}`, number> = { "x-a": 3 };
  check(patterns["x-a"] === 3, 7);
  const numbers: Record<number, string> = { 1: "one" };
  numbers[2] = "two";
  check(numbers[1] + numbers["2"] === "onetwo", 8);
  check(total(pair, ["a", "b"]) === 8, 9);
  return failed;
}
