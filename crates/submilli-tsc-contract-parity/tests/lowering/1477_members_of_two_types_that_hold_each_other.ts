// result: twig undefined; 1 undefined; 1; 2 twig other; 4 undefined; 3 undefined; 5 5 undefined; 6 7
// Two types that hold each other through a method's result, each with the
// members of an intersection: the tree names one where a value of it is held
// and writes it out where it is read (I-3332). So it does of one type held in
// several structures, and of a pattern's name with a default of the class.
class Leaf {
  size = 1;
  twig(n: number): (Twig & { length: number }) | null {
    return n > 0 ? new Twig() : null;
  }
}
class Twig {
  length = 2;
  name = "twig";
  leaf(n: number): (Leaf & { size: number }) | undefined {
    return n > 0 ? new Leaf() : undefined;
  }
}
type Left = { left: number; to(n: number): { right?: Right & { right: number } } };
type Right = { right: number; back(n: number): (Left & { left: number }) | null };
function left(): Left {
  return { left: 3, to: (n) => (n > 0 ? { right: right() } : {}) };
}
function right(): Right {
  return { right: 4, back: (n) => (n > 0 ? left() : null) };
}
class Held {
  size = 5;
  later(): () => Held & { size: number } {
    return () => this;
  }
  found(n: number): { hit?: Held & { size: number } } {
    return n > 0 ? { hit: this } : {};
  }
}
class Slot {
  size = 6;
  other(): (Slot & { size: number }) | null {
    return null;
  }
}

function main(): string {
  const leaf = new Leaf();
  const found = leaf.twig(1);
  const { name = "none" } = leaf.twig(0) ?? { name: "other" };
  const held = new Held();
  const slot: { some?: Slot & { size: number } } = {};
  const { some = new Slot() } = slot;
  slot.some = Object.assign(new Slot(), { size: 7 });
  const { some: full = new Slot() } = slot;
  return [
    `${leaf.twig(1)?.name} ${leaf.twig(0)?.name}`,
    `${leaf.twig(1)?.leaf(1)?.size} ${leaf.twig(1)?.leaf(0)?.twig(1)?.length}`,
    `${leaf.twig(1)?.leaf(1)?.twig(1)?.leaf(1)?.size}`,
    `${found?.length} ${found === null ? "absent" : found.name} ${name}`,
    `${left().to(1).right?.right} ${left().to(0).right?.right}`,
    `${left().to(1).right?.back(1)?.left} ${left().to(1).right?.back(0)?.to(1).right?.right}`,
    `${held.found(1).hit?.size} ${held.later()().found(1).hit?.size} ${held.found(0).hit?.size}`,
    `${some.size} ${full.size}`,
  ].join("; ");
}
