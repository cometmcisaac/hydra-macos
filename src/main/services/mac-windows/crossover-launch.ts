import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { resolveLaunchCommand } from "../../helpers/resolve-launch-command.js";

/**
 * Launches CrossOver games through CrossOver's own `wine` binary instead of
 * handing the executable to the CrossOver app with `shell.openPath`.
 *
 * The app hand-off works when CrossOver is healthy, but if the app has a wedged
 * launch queue the game silently never starts and Hydra sees no error at all.
 * Spawning `wine --bottle ...` ourselves keeps the CrossOver backend (same
 * bottle, same D3DMetal settings) while giving Hydra stdout/stderr and an exit
 * code to report.
 */

export interface CrossOverLaunchLogger {
  info: (message: string, context?: Record<string, unknown>) => void;
  warn: (message: string, context?: Record<string, unknown>) => void;
  error: (message: string, context?: Record<string, unknown>) => void;
}

export interface CrossOverLaunchExit {
  code: number | null;
  signal: NodeJS.Signals | null;
  output: string[];
}

export interface LaunchWithCrossOverOptions {
  prefixPath: string;
  executablePath: string;
  launchOptions?: string | null;
  logger: CrossOverLaunchLogger;
  onExit?: (result: CrossOverLaunchExit) => void;
  /** Test seams. Production callers leave these undefined. */
  wineBinary?: string;
  bottleName?: string | null;
  bottleRoots?: string[];
  applicationRoots?: string[];
}

const CROSSOVER_WINE_RELATIVE_PATH = [
  "Contents",
  "SharedSupport",
  "CrossOver",
  "bin",
  "wine",
];

const CROSSOVER_APP_NAME = /^CrossOver(?: .*)?\.app$/i;

const getDefaultApplicationRoots = (homeDir = os.homedir()) => [
  "/Applications",
  path.join(homeDir, "Applications"),
];

const isExecutableFile = (filePath: string) =>
  fs.promises
    .access(filePath, fs.constants.X_OK)
    .then(() => true)
    .catch(() => false);

const getAppPreference = (appName: string) => {
  if (appName === "CrossOver.app") return 0;
  if (appName === "CrossOver Preview.app") return 1;
  return 2;
};

/**
 * Finds the `wine` launcher inside an installed CrossOver app bundle. Prefers
 * the release app over previews, then falls back to whichever bundle exists.
 */
export const findCrossOverWineBinary = async (
  applicationRoots: string[] = getDefaultApplicationRoots()
): Promise<string | null> => {
  const appBundles: string[] = [];

  for (const root of applicationRoots) {
    const entries = await fs.promises
      .readdir(root, { withFileTypes: true })
      .catch(() => []);

    for (const entry of entries) {
      if (!entry.isDirectory() || !CROSSOVER_APP_NAME.test(entry.name))
        continue;
      appBundles.push(path.join(root, entry.name));
    }
  }

  appBundles.sort((left, right) => {
    const preference =
      getAppPreference(path.basename(left)) -
      getAppPreference(path.basename(right));
    return preference !== 0 ? preference : left.localeCompare(right);
  });

  for (const appBundle of appBundles) {
    const wineBinary = path.join(appBundle, ...CROSSOVER_WINE_RELATIVE_PATH);
    if (await isExecutableFile(wineBinary)) return wineBinary;
  }

  return null;
};

/**
 * Where CrossOver's `wine --bottle <name>` looks a bottle up. This is *not*
 * every root Hydra discovers bottles in: the Preview GUI keeps bottles under
 * `~/CXPBottles`, but the wine binary only searches the Application Support
 * directories (bottles elsewhere reach it through symlinks registered there).
 * Passing a name it cannot resolve fails the launch outright.
 */
const getCrossOverWineSearchRoots = (homeDir = os.homedir()) => [
  path.join(homeDir, "Library", "Application Support", "CrossOver", "Bottles"),
  "/Library/Application Support/CrossOver/Bottles",
];

/**
 * CrossOver's `--bottle` takes the registered bottle name, not its path. The
 * bottles Hydra resolves live outside the searchable roots and are registered
 * as symlinks, so look the name up by canonical path. Returns null when the
 * bottle has no entry CrossOver can find by name — the caller then falls back
 * to `WINEPREFIX` instead of passing a name the wine binary would reject.
 */
export const resolveCrossOverBottleName = async (
  prefixPath: string,
  bottleRoots: string[] = getCrossOverWineSearchRoots()
): Promise<string | null> => {
  const canonicalPrefix = await fs.promises
    .realpath(prefixPath)
    .catch(() => path.resolve(prefixPath));

  for (const root of bottleRoots) {
    const entries = await fs.promises
      .readdir(root, { withFileTypes: true })
      .catch(() => []);

    for (const entry of entries) {
      if (entry.name.startsWith(".")) continue;

      const canonicalEntry = await fs.promises
        .realpath(path.join(root, entry.name))
        .catch(() => null);

      if (canonicalEntry === canonicalPrefix) return entry.name;
    }
  }

  return null;
};

export interface CrossOverLaunchCommand {
  command: string;
  args: string[];
  env: Record<string, string>;
}

export const buildCrossOverLaunchCommand = ({
  wineBinary,
  bottleName,
  prefixPath,
  executablePath,
  launchOptions,
}: {
  wineBinary: string;
  bottleName: string | null;
  prefixPath: string;
  executablePath: string;
  launchOptions?: string | null;
}): CrossOverLaunchCommand => {
  const baseArgs: string[] = [];

  if (bottleName) {
    baseArgs.push("--bottle", bottleName);
  }

  baseArgs.push("--workdir", path.dirname(executablePath), executablePath);

  const resolved = resolveLaunchCommand({
    baseCommand: wineBinary,
    baseArgs,
    launchOptions,
  });

  return {
    ...resolved,
    env: {
      // `--bottle` sets WINEPREFIX itself; only provide it when the bottle is
      // not registered by name.
      ...(bottleName ? {} : { WINEPREFIX: prefixPath }),
      ...resolved.env,
    },
  };
};

const MAX_OUTPUT_LINES = 60;
const MAX_LINE_LENGTH = 2_000;

const createOutputTail = (limit: number) => {
  let pending = "";
  const lines: string[] = [];

  const push = (chunk: string) => {
    pending += chunk;
    const parts = pending.split(/\r?\n/);
    pending = parts.pop() ?? "";

    for (const part of parts) {
      if (!part) continue;
      lines.push(part.slice(0, MAX_LINE_LENGTH));
    }

    if (lines.length > limit) lines.splice(0, lines.length - limit);
  };

  const snapshot = () => {
    const output = pending
      ? [...lines, pending.slice(0, MAX_LINE_LENGTH)]
      : [...lines];
    return output;
  };

  return { push, snapshot };
};

export const launchWithCrossOver = async (
  options: LaunchWithCrossOverOptions
): Promise<boolean> => {
  const {
    prefixPath,
    executablePath,
    launchOptions,
    logger,
    onExit,
    bottleRoots,
    applicationRoots,
  } = options;

  const wineBinary =
    options.wineBinary ?? (await findCrossOverWineBinary(applicationRoots));

  if (!wineBinary) {
    logger.warn("[CrossOver] Could not find the CrossOver Wine binary", {
      prefixPath,
      executablePath,
    });
    return false;
  }

  const bottleName =
    options.bottleName ??
    (await resolveCrossOverBottleName(prefixPath, bottleRoots));

  const command = buildCrossOverLaunchCommand({
    wineBinary,
    bottleName,
    prefixPath,
    executablePath,
    launchOptions,
  });

  const output = createOutputTail(MAX_OUTPUT_LINES);

  return await new Promise<boolean>((resolve) => {
    const processRef = spawn(command.command, command.args, {
      detached: true,
      stdio: ["ignore", "pipe", "pipe"],
      cwd: path.dirname(executablePath),
      env: {
        ...process.env,
        ...command.env,
      },
    });

    const collect = (chunk: Buffer | string) => output.push(String(chunk));

    processRef.stdout?.on("data", collect);
    processRef.stderr?.on("data", collect);

    processRef.once("error", (error) => {
      logger.error("[CrossOver] Failed to start CrossOver Wine", {
        prefixPath,
        executablePath,
        bottleName,
        wineBinary,
        errorMessage: error instanceof Error ? error.message : String(error),
      });
      resolve(false);
    });

    processRef.once("spawn", () => {
      logger.info("[CrossOver] Launched game through CrossOver Wine", {
        prefixPath,
        executablePath,
        bottleName,
        wineBinary,
        command: command.command,
        args: command.args,
      });
      processRef.unref();
      resolve(true);
    });

    processRef.once("exit", (code, signal) => {
      const tail = output.snapshot();

      if (code !== 0) {
        logger.error("[CrossOver] CrossOver Wine exited with an error", {
          prefixPath,
          executablePath,
          bottleName,
          code,
          signal,
          output: tail,
        });
      } else {
        logger.info("[CrossOver] CrossOver Wine exited", {
          prefixPath,
          executablePath,
          bottleName,
          code,
          signal,
        });
      }

      onExit?.({ code, signal, output: tail });
    });
  });
};
