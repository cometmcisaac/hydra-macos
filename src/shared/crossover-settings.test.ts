import assert from "node:assert/strict";
import { describe, it } from "node:test";

import {
  DEFAULT_GAME_CROSSOVER_SETTINGS,
  hasAnyCrossoverSetting,
  normalizeGameCrossoverSettings,
  supportsAppleRayTracing,
} from "./crossover-settings.js";

describe("normalizeGameCrossoverSettings", () => {
  it("returns defaults for garbage input", () => {
    assert.deepEqual(
      normalizeGameCrossoverSettings(null),
      DEFAULT_GAME_CROSSOVER_SETTINGS
    );
    assert.deepEqual(
      normalizeGameCrossoverSettings("nope"),
      DEFAULT_GAME_CROSSOVER_SETTINGS
    );
    assert.deepEqual(
      normalizeGameCrossoverSettings({ renderer: "vulkan", msync: "yes" }),
      { ...DEFAULT_GAME_CROSSOVER_SETTINGS }
    );
  });

  it("keeps valid values and drops unknown backends", () => {
    const normalized = normalizeGameCrossoverSettings({
      renderer: "d3dmetal",
      msync: true,
      metalFx: true,
      nvExtensions: false,
      dxr: null,
      mtl4: true,
      metalHud: false,
    });

    assert.deepEqual(normalized, {
      renderer: "d3dmetal",
      msync: true,
      metalFx: true,
      nvExtensions: false,
      dxr: null,
      mtl4: true,
      metalHud: false,
    });
  });
});

describe("hasAnyCrossoverSetting", () => {
  it("is false for empty/null defaults", () => {
    assert.equal(hasAnyCrossoverSetting(null), false);
    assert.equal(hasAnyCrossoverSetting(undefined), false);
    assert.equal(
      hasAnyCrossoverSetting(DEFAULT_GAME_CROSSOVER_SETTINGS),
      false
    );
  });

  it("is true when any value is set", () => {
    assert.equal(
      hasAnyCrossoverSetting({
        ...DEFAULT_GAME_CROSSOVER_SETTINGS,
        msync: true,
      }),
      true
    );
    assert.equal(
      hasAnyCrossoverSetting({
        ...DEFAULT_GAME_CROSSOVER_SETTINGS,
        renderer: "dxmt",
      }),
      true
    );
    // Explicit false is still a deliberate choice.
    assert.equal(
      hasAnyCrossoverSetting({
        ...DEFAULT_GAME_CROSSOVER_SETTINGS,
        dxr: false,
      }),
      true
    );
    assert.equal(
      hasAnyCrossoverSetting({
        ...DEFAULT_GAME_CROSSOVER_SETTINGS,
        metalHud: true,
      }),
      true
    );
  });
});

describe("supportsAppleRayTracing", () => {
  it("hides the setting on M1 and M2 chips", () => {
    assert.equal(supportsAppleRayTracing("Apple M1"), false);
    assert.equal(supportsAppleRayTracing("Apple M1 Pro"), false);
    assert.equal(supportsAppleRayTracing("Apple M1 Max"), false);
    assert.equal(supportsAppleRayTracing("Apple M2"), false);
    assert.equal(supportsAppleRayTracing("Apple M2 Ultra"), false);
  });

  it("shows the setting on M3 and newer", () => {
    assert.equal(supportsAppleRayTracing("Apple M3"), true);
    assert.equal(supportsAppleRayTracing("Apple M3 Max"), true);
    assert.equal(supportsAppleRayTracing("Apple M4 Pro"), true);
    assert.equal(supportsAppleRayTracing("Apple M10"), true);
  });

  it("defaults to supported for non-Apple-silicon strings", () => {
    assert.equal(supportsAppleRayTracing(""), true);
    assert.equal(supportsAppleRayTracing("Intel(R) Core(TM) i7-9750H"), true);
    assert.equal(supportsAppleRayTracing("Unknown"), true);
  });
});
