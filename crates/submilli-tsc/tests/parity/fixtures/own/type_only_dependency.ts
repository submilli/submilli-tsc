// DIA-004 own fixture (P-0556): a dependency of a dependency (the package
// `@acme/inner` of the check), which is not the program's own.
import { value } from "@acme/inner";
console.log(value);
