export interface Node {
  name: string;
  kids: Partial<Node>[];
}

export function make(): Node {
  return { name: "r", kids: [{ name: "k" }] };
}

export function count(n: Partial<Node>): number {
  return n.kids === undefined ? 1 : n.kids.length + 1;
}
