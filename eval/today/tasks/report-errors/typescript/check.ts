import { passed } from "./report.ts";

for (const name of ["run.json", "missing.json", "broken.json", "old.json", "empty.json", "last run.json"]) {
  try {
    console.log(passed(name));
  } catch (error) {
    if (!(error instanceof Error)) throw error;
    console.log(error.message);
  }
}
