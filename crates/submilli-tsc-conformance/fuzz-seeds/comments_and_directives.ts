#!/usr/bin/env node
/** Adds {@link a}. @param {number} a the first @returns {string} @template T @deprecated */
export function add(a: number, /* inline */ b = 1): number { return a + b; } // @ts-ignore
// @ts-expect-error because
const wrong: string = 1;
/** @type {{ a: number, b?: string[] }} @see {add} ``` code ``` */
const held = { a: 1 };
// @ts-nocheck
"use strict";
const s = "\u{1F600}\x41\0\
continued", t = `\${no} ${`in ${1}`}`, r = /[/\]]+(?<name>a|b)\k<name>(?=c)/giu, n = 1_000.5e-3 + 0xFFn + .5;
let α = 1, \u0061b = 2, 𠮷 = 3; label: { break label; } ;;; a
  ++α
export { α as "a string name" };
