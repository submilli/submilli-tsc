// result: reached lib shared zeta effects alpha0 alpha1 last test | 12 13 13 10 12 l
import { start } from "@t/geo";
import { log, logged } from "@t/log";
import { z, shape } from "../src/zeta";
import * as again from "../src/zeta";
import { d } from "../src/dropped";
import type { Shape } from "../src/types";
import "../src/effects";
import { count } from "../src/shared";
import { base } from "../src/reached";

log("test");

import { renamed, l } from "../src/listed";

function main(): string {
  const s: Shape = shape();
  return `${logged()} | ${again.z} ${renamed} ${count} ${base * start() / 10} ${s.w} ${l}`;
}
