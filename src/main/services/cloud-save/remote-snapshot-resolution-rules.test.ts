import assert from "node:assert/strict";
import { describe, it } from "node:test";

// @ts-ignore The Node ESM test runner requires the source extension.
import {
  buildRemoteSnapshotResolutionRules,
  inferRemoteSnapshotRuleKind,
} from "./remote-snapshot-resolution-rules.ts";

const currentGlobRule = {
  rawPath: "<winLocalAppData>/Sandfall/Saved/SaveGames/<storeUserId>/*.sav",
};

describe("remote snapshot resolution rules", () => {
  it("infers file kinds for glob and dotted-basename patterns", () => {
    assert.equal(
      inferRemoteSnapshotRuleKind(
        "<winLocalAppData>/Sandfall/Saved/SaveGames/<storeUserId>/**/*.sav"
      ),
      "file"
    );
    assert.equal(
      inferRemoteSnapshotRuleKind("<winLocalAppData>/Game/SaveFile.sav"),
      "file"
    );
  });

  it("infers dir kinds for directory patterns", () => {
    assert.equal(
      inferRemoteSnapshotRuleKind(
        "<winLocalAppData>/Sandfall/Saved/Config/Windows"
      ),
      "dir"
    );
    assert.equal(
      inferRemoteSnapshotRuleKind("<winPublic>/Documents/Steam/RUNE/1903340/"),
      "dir"
    );
  });

  it("synthesizes a resolution rule for an obsolete snapshot pattern", () => {
    const rules = buildRemoteSnapshotResolutionRules(
      [
        {
          rawPath:
            "<winLocalAppData>/Sandfall/Saved/SaveGames/<storeUserId>/**/*.sav",
        },
        { rawPath: currentGlobRule.rawPath },
      ],
      [currentGlobRule]
    );

    assert.deepEqual(rules, [
      {
        kind: "file",
        rawPath:
          "<winLocalAppData>/Sandfall/Saved/SaveGames/<storeUserId>/**/*.sav",
        source: "remote-snapshot",
        when: [],
      },
    ]);
  });

  it("does not duplicate rules the current manifest still provides", () => {
    assert.deepEqual(
      buildRemoteSnapshotResolutionRules(
        [{ rawPath: "<winLocalAppData>\\Game\\SaveGames\\*.sav" }],
        [{ rawPath: "<winLocalAppData>/Game/SaveGames/*.sav" }]
      ),
      []
    );
  });

  it("leaves custom paths for per-device confirmation", () => {
    assert.deepEqual(
      buildRemoteSnapshotResolutionRules(
        [
          {
            rawPath:
              "<custom><windows><winLocalAppData>/Sandfall/Saved/SaveGames/76561197960271872/Backup",
          },
        ],
        []
      ),
      []
    );
  });

  it("leaves emulator saves to their provider destination bindings", () => {
    assert.deepEqual(
      buildRemoteSnapshotResolutionRules(
        [{ rawPath: "<emulator>/rpcs3/NPUB31419/12345678" }],
        []
      ),
      []
    );
  });
});
