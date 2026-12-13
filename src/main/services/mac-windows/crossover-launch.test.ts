import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, describe, it } from "node:test";

import {
  buildCrossOverLaunchCommand,
  findCrossOverWineBinary,
  launchWithCrossOver,
  resolveCrossOverBottleName,
} from "./crossover-launch.js";

let sandbox: string;

before(() => {
  sandbox = fs.realpathSync(
    fs.mkdtempSync(path.join(os.tmpdir(), "hydra-crossover-launch-"))
  );
});

after(() => {
  fs.rmSync(sandbox, { recursive: true, force: true });
});

const createWineBinary = (appRoot: string, appName: string) => {
  const wineBinary = path.join(
    appRoot,
    appName,
    "Contents",
    "SharedSupport",
    "CrossOver",
    "bin",
    "wine"
  );
  fs.mkdirSync(path.dirname(wineBinary), { recursive: true });
  fs.writeFileSync(wineBinary, "#!/bin/sh\n");
  fs.chmodSync(wineBinary, 0o755);
  return wineBinary;
};

const createLogger = () => {
  const entries: Array<{ level: string; message: string }> = [];

  return {
    entries,
    info: (message: string) => entries.push({ level: "info", message }),
    warn: (message: string) => entries.push({ level: "warn", message }),
    error: (message: string) => entries.push({ level: "error", message }),
  };
};

describe("CrossOver Wine discovery", () => {
  it("finds the wine binary inside a CrossOver Preview bundle", async () => {
    const apps = path.join(sandbox, "preview-apps");
    const expected = createWineBinary(apps, "CrossOver Preview.app");

    assert.equal(await findCrossOverWineBinary([apps]), expected);
  });

  it("prefers the release app over a preview", async () => {
    const apps = path.join(sandbox, "both-apps");
    createWineBinary(apps, "CrossOver Preview.app");
    const expected = createWineBinary(apps, "CrossOver.app");

    assert.equal(await findCrossOverWineBinary([apps]), expected);
  });

  it("ignores bundles without a wine binary and returns null when none exist", async () => {
    const apps = path.join(sandbox, "broken-apps");
    fs.mkdirSync(path.join(apps, "CrossOver Beta.app"), { recursive: true });

    assert.equal(await findCrossOverWineBinary([apps]), null);
  });
});

describe("CrossOver bottle name resolution", () => {
  it("resolves the registered name for a bottle outside the bottle root", async () => {
    const root = path.join(sandbox, "bottles");
    const external = path.join(sandbox, "external", "External Drive");
    fs.mkdirSync(external, { recursive: true });
    fs.mkdirSync(root, { recursive: true });
    fs.symlinkSync(external, path.join(root, "External Drive"));

    assert.equal(
      await resolveCrossOverBottleName(external, [root]),
      "External Drive"
    );
  });

  it("returns null when the bottle is not registered in a searchable root", async () => {
    const external = path.join(sandbox, "unregistered", "My Bottle");
    fs.mkdirSync(external, { recursive: true });

    // No entry in the roots `wine --bottle` searches: returning the folder
    // name would make CrossOver reject the launch, so the caller falls back
    // to WINEPREFIX instead.
    assert.equal(
      await resolveCrossOverBottleName(external, [
        path.join(sandbox, "empty-bottles"),
      ]),
      null
    );
  });
});

describe("CrossOver launch command", () => {
  const executablePath =
    "/Volumes/Comet's SSD/Windows/External Drive/drive_c/Games/CONTROL Resonant/CONTROLResonant.exe";

  it("uses --bottle, --workdir and the executable path", () => {
    const command = buildCrossOverLaunchCommand({
      wineBinary: "/Applications/CrossOver Preview.app/wine",
      bottleName: "External Drive",
      prefixPath: "/Volumes/Comet's SSD/Windows/External Drive",
      executablePath,
    });

    assert.equal(command.command, "/Applications/CrossOver Preview.app/wine");
    assert.deepEqual(command.args, [
      "--bottle",
      "External Drive",
      "--workdir",
      "/Volumes/Comet's SSD/Windows/External Drive/drive_c/Games/CONTROL Resonant",
      executablePath,
    ]);
    assert.deepEqual(command.env, {});
  });

  it("falls back to WINEPREFIX when the bottle has no registered name", () => {
    const command = buildCrossOverLaunchCommand({
      wineBinary: "/Applications/CrossOver Preview.app/wine",
      bottleName: null,
      prefixPath: "/Volumes/Comet's SSD/Windows/External Drive",
      executablePath,
    });

    assert.deepEqual(command.args.slice(0, 2), [
      "--workdir",
      "/Volumes/Comet's SSD/Windows/External Drive/drive_c/Games/CONTROL Resonant",
    ]);
    assert.equal(
      command.env.WINEPREFIX,
      "/Volumes/Comet's SSD/Windows/External Drive"
    );
  });

  it("appends launch options after the executable", () => {
    const command = buildCrossOverLaunchCommand({
      wineBinary: "/Applications/CrossOver Preview.app/wine",
      bottleName: "External Drive",
      prefixPath: "/Volumes/Comet's SSD/Windows/External Drive",
      executablePath,
      launchOptions: "/WineDetectionEnabled:False",
    });

    assert.equal(command.args.at(-1), "/WineDetectionEnabled:False");
  });
});

describe("CrossOver launch error reporting", () => {
  const createFakeWine = (script: string) => {
    const wineBinary = path.join(sandbox, "fake-wine");
    fs.mkdirSync(path.dirname(wineBinary), { recursive: true });
    fs.writeFileSync(wineBinary, script);
    fs.chmodSync(wineBinary, 0o755);
    return wineBinary;
  };

  it("captures stderr and the exit code when Wine fails", async () => {
    const wineBinary = createFakeWine(
      "#!/bin/sh\necho 'err:module:loader_init boom' >&2\nexit 3\n"
    );
    const executablePath = path.join(sandbox, "game", "Game.exe");
    fs.mkdirSync(path.dirname(executablePath), { recursive: true });
    fs.writeFileSync(executablePath, "");

    const exit = await new Promise<{
      code: number | null;
      output: string[];
    }>((resolve) => {
      void launchWithCrossOver({
        prefixPath: path.join(sandbox, "bottle"),
        executablePath,
        wineBinary,
        bottleName: "Test Bottle",
        logger: createLogger(),
        onExit: ({ code, output }) => resolve({ code, output }),
      });
    });

    assert.equal(exit.code, 3);
    assert.ok(
      exit.output.some((line) => line.includes("loader_init boom")),
      `expected stderr in ${JSON.stringify(exit.output)}`
    );
  });

  it("returns false when the Wine binary cannot be spawned", async () => {
    const executablePath = path.join(sandbox, "game-2", "Game.exe");
    fs.mkdirSync(path.dirname(executablePath), { recursive: true });
    fs.writeFileSync(executablePath, "");

    const logger = createLogger();
    const launched = await launchWithCrossOver({
      prefixPath: path.join(sandbox, "bottle"),
      executablePath,
      wineBinary: path.join(sandbox, "missing-wine"),
      bottleName: "Test Bottle",
      logger,
    });

    assert.equal(launched, false);
    assert.ok(logger.entries.some((entry) => entry.level === "error"));
  });
});
