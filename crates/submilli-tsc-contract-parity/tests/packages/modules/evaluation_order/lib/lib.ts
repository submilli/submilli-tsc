import { b } from "./b";
import { a } from "./a";
import type { Shape } from "./types";

export type { Shape } from "./types";

console.log("lib");

export function total(s: Shape): number {
  return a + b + s.n;
}
