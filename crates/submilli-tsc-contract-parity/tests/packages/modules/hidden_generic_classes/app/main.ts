// result: 1 1 1 2 2 3 3 4 4
import { Item, "a#b" as N, "a-b" as M, ab as K, alone } from "@t/lib";
import type { Alone } from "@t/lib";

function main(): string {
  const n: N<number> = new N<number>(1);
  const m: M<string> = new M<string>("2");
  const k: K<number> = new K<number>(3);
  const l: Alone<number> = alone(4);
  const out: string[] = [String(n.value)];
  n.next = new Item<N<number>>(n);
  m.next = new Item<M<string>>(m);
  k.next = new Item<K<number>>(k);
  l.next = new Item<Alone<number>>(l);
  out.push(String(n.next.id.value), String(n.next.id.next === null ? 0 : 1));
  out.push(m.value, m.next.id.value);
  out.push(String(k.value), String(k.next.id.value));
  out.push(String(l.value), String(l.next.id.value));
  return out.join(" ");
}
