import assert from "node:assert/strict";
import { describe, it } from "node:test";

// @ts-ignore The Node ESM test runner requires the source extension.
import { collectSharedPathDeleteExclusions } from "./delete-local-target-selection.ts";

const source = (entryId: string, absolutePath: string) => ({
  entryId,
  absolutePath,
});

const keyOf = (absolutePath: string) => absolutePath.toLowerCase();

const exclusions = (
  sourceFiles: ReturnType<typeof source>[],
  requested: string[]
) =>
  collectSharedPathDeleteExclusions({
    sourceFiles,
    requestedEntryIds: new Set(requested),
    entryIdOf: (file) => file.entryId,
    pathKeyOf: keyOf,
  });

describe("shared-path delete exclusions", () => {
  it("skips a requested identity whose path survives under another identity", () => {
    const result = exclusions(
      [
        source("legacy", "C:/Saves/Data.sav"),
        source("current", "c:/saves/data.sav"),
        source("other", "C:/Saves/Other.sav"),
      ],
      ["legacy", "other"]
    );

    assert.deepEqual([...result], ["legacy"]);
  });

  it("allows deletion when every identity claiming the path is requested", () => {
    const result = exclusions(
      [
        source("legacy", "C:/Saves/Data.sav"),
        source("current", "C:/Saves/Data.sav"),
      ],
      ["legacy", "current"]
    );

    assert.deepEqual([...result], []);
  });

  it("allows deletion of unshared paths", () => {
    const result = exclusions(
      [source("a", "C:/Saves/A.sav"), source("b", "C:/Saves/B.sav")],
      ["a"]
    );

    assert.deepEqual([...result], []);
  });
});
