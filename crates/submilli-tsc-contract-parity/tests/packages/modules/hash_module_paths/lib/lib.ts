import { C, f } from "./a";
import { "<closure>" as four } from "./a#f";
import { s, m, bump } from "./a#C#static";
import * as pct from "./a%23C%23static";

export { C as Generic, Level, identity, named, add } from "./d#e/f#g";
export type { Named } from "./d#e/f#g";
export * from "./a#C#static";

export function read(): string {
  const one = f;
  const held = four;
  bump();
  return `${C.s} ${C.m()} ${s} ${m()} ${pct.s} ${one()} ${held()}`;
}
