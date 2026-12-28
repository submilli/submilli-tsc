// result: a:z|b:z a:z|a!:z|1 2
// The entries of a subclass of `Map`, by the library's `entries()` or by one of
// its own that makes each tuple it gives, held at a wider type (I-1704, PRF-117).
type Wide = Iterator<[string, number | string]>;

class Plain extends Map<string, number> {
  total(): number {
    return this.size;
  }
}

class Backwards extends Map<string, number> {
  override entries(): Iterator<[string, number]> {
    return [...super.entries()].reverse().values();
  }
}

class Loud extends Map<string, number> {
  override entries(): Iterator<[string, number]> {
    return Array.from(this, (entry): [string, number] => [entry[0] + "!", entry[1]]).values();
  }
}

function show(entries: Wide): string {
  const out: string[] = [];
  for (const entry of [...(entries as Iterable<[string, number | string]>)]) {
    entry[1] = "z";
    out.push(entry.join(":"));
  }
  return out.join(" ");
}

function main(): string {
  const plain = new Plain();
  plain.set("a", 1);
  const backwards = new Backwards();
  backwards.set("a", 1);
  backwards.set("b", 2);
  const loud = new Loud();
  loud.set("a", 1);
  const p: Wide = plain.entries();
  const b: Wide = backwards.entries();
  const l: Wide = loud.entries();
  const shown = [show(p), show(b), show(l)].join("|");
  return shown + "|" + String(plain.get("a")) + " " + String(backwards.get("b"));
}
