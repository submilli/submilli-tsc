// result: r 2 1 k
import { make, count } from "@test/nodes";
import type { Node } from "@test/nodes";

function main(): string {
  const n: Node = make();
  const k: Partial<Node> = n.kids[0] ?? {};
  return `${n.name} ${count({ ...n })} ${count(k)} ${k.name}`;
}
