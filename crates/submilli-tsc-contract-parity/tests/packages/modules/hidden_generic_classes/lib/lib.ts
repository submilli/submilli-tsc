import { L } from "./n4";
export { Item } from "./item";
export { N as "a#b" } from "./n1";
export { M as "a-b" } from "./n2";
export { K as ab } from "./n3";
export type { L as Alone } from "./n4";
export function alone(v: number): L<number> {
  return new L<number>(v);
}
