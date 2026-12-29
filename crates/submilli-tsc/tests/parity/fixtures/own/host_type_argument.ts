// DIA-004 own fixture (P-0530): a host function that needs its type argument.
import * as llm from "submilli:llm";
const answer = llm.call("model", "prompt");
