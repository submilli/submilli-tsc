export type { Point } from "@t/base";
export * from "./more";

export function sum(p: Point): number {
  return p.x + p.y;
}

import type { Point } from "@t/base";
