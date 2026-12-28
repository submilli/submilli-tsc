// result: a:z b:z|a:z b:z|a:z b:z|a:z b:z c:z|a:z b:z|a:z b:z|a:1 b:2|1,2
// The entries of a map held at a wider type in an aliased run, at a type
// parameter's bound, and in the arrays that a spread and `Array.from` make:
// each a tuple made at its step, which the map does not hold (I-1704, PRF-117).
type Wide = Iterable<[string, number | string]>;

function show(entries: Wide): string {
  const out: string[] = [];
  for (const entry of [...entries]) {
    entry[1] = "z";
    out.push(entry.join(":"));
  }
  return out.join(" ");
}

function same<T extends Wide>(entries: T): T {
  return entries;
}

function main(): string {
  const m = new Map<string, number>([["a", 1], ["b", 2]]);
  let narrow: Iterator<[string, number]> = m.entries();
  let any: unknown = narrow;
  let wide: Wide = [];
  const seen: string[] = [];
  wide = narrow = m.entries();
  seen.push(show(wide));
  wide = any = narrow = m.entries();
  seen.push(show(wide));
  const one: Iterable<[string, number]> = (wide = m);
  seen.push(show(wide));
  const more: [string, number | string][] = [...m, ["c", "q"]];
  seen.push(show(more));
  seen.push(show(Array.from(m)));
  const listed: [string, number | string][] = Array.from(m.entries());
  seen.push(show(listed));
  seen.push([...same(m.entries())].map((entry) => entry.join(":")).join(" "));
  seen.push([...one].map((entry) => entry[1].toFixed(0)).join(","));
  return seen.join("|");
}
