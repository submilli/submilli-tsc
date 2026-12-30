// throws: no such row: b
// A default that throws at a place a circular read reaches: the statements
// before it ran, and the later elements' defaults do not.
function id<T>(x: T): T {
  return x;
}
const rows: { [k: string]: number } = { a: 1 };
const seen: string[] = [];
function row(o: { [k: string]: number }): number {
  for (const key of Object.keys(o)) {
    seen.push(key);
    if (rows[key] === undefined) {
      throw new Error(`no such row: ${seen.join()}`);
    }
  }
  return seen.length;
}
function main(): number {
  const [k, t = row({ [k]: 1 }), u = id(seen.push(k))] = id(["b"]);
  return t + u;
}
