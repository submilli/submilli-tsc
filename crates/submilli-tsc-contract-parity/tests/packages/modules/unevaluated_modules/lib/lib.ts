import { box } from "./state";
import type { Tag } from "./tags";
import { unused, Shape } from "./elided";

export type { Tag } from "./tags";
export { Point } from "./points";

export function get(): number {
  return box.n;
}

export function tag(): Tag {
  return { label: "t" };
}

function width(s: Shape): number {
  return s.w;
}
