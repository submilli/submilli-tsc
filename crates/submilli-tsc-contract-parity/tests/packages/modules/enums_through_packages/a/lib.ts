import { Level } from "@t/lib";
export * from "./names";
export interface Box {
  level: Level;
  only: Level.High;
}
export function high(): Level {
  return Level.High;
}
