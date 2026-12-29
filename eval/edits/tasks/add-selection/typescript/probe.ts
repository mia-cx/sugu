import type { Selection } from "./selection.ts";

type Exposed = Exclude<keyof Selection, "mirror" | "area" | "drop">;
export const hidden: [Exposed] extends [never] ? "hidden" : "exposed" = "exposed";
