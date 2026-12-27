import { bump } from "./shared";
import { log } from "@t/log";
import type { Shape } from "./types";

log("zeta");

export const z: number = bump();

export function shape(): Shape {
  return { w: z };
}
