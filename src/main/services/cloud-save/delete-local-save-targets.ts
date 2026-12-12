import { realpathSync } from "node:fs";
import path from "node:path";

import type { DeleteLocalSaveTarget, LocalGameSnapshotContext } from "@types";

import { NativeAddon } from "../native-addon";
import { logger } from "../logger";
import { cloudSaveFileKey } from "./cloud-save-contract";
import { collectSharedPathDeleteExclusions } from "./delete-local-target-selection";

const deletePathKey = (context: LocalGameSnapshotContext) => {
  const caseSensitive =
    context.pathContext.platform === "linux" &&
    !context.pathContext.executablePath?.toLowerCase().endsWith(".exe");
  return (absolutePath: string) => {
    const resolved = path.resolve(absolutePath);
    let canonical = resolved;
    try {
      canonical = realpathSync.native(resolved);
    } catch {
      // Fall back to the lexical path when the file no longer exists.
    }
    const normalized = canonical.replaceAll("\\", "/").normalize("NFC");
    return caseSensitive ? normalized : normalized.toLowerCase();
  };
};

export const deleteLocalSaveTargets = async (
  context: LocalGameSnapshotContext,
  entryIds: string[],
  assertEnvironmentCurrent?: () => Promise<void>,
  cleanupRootPaths: string[] = []
) => {
  const requestedIds = new Set(entryIds);
  // A disk file claimed by several snapshot identities must survive while
  // any identity claiming it is not being deleted.
  const sharedPathExclusions = collectSharedPathDeleteExclusions({
    sourceFiles: context.sourceFiles,
    requestedEntryIds: requestedIds,
    entryIdOf: (file) => cloudSaveFileKey(file),
    pathKeyOf: deletePathKey(context),
  });
  if (sharedPathExclusions.size > 0) {
    logger.warn(
      "[Cloud Save] Skipping local deletions for paths still claimed by a surviving save identity",
      { skippedEntryCount: sharedPathExclusions.size }
    );
  }
  const deletableIds = new Set(
    [...requestedIds].filter((entryId) => !sharedPathExclusions.has(entryId))
  );
  const targets: DeleteLocalSaveTarget[] = context.sourceFiles
    .filter((file) => deletableIds.has(cloudSaveFileKey(file)))
    .map((file) => ({
      variantId: file.variantId,
      rawPath: file.rawPath,
      relativePath: file.relativePath,
      targetPath: file.absolutePath,
      restoreRootPath: file.localBindings.concretePath,
      expectedHash: file.hash,
      expectedSizeBytes: file.sizeBytes,
    }));

  if (targets.length !== deletableIds.size) {
    throw new Error("cloud_save_delete_local_target_missing");
  }
  if (targets.length === 0) {
    return {
      deletedFiles: [],
      deletedDirectories: [],
      cleanupFailureCount: 0,
    };
  }

  await assertEnvironmentCurrent?.();
  const result = await NativeAddon.deleteLocalSaveTargets(
    targets,
    cleanupRootPaths
  );
  if (result.cleanupFailureCount > 0) {
    logger.warn("[Cloud Save] Failed to clean committed delete artifacts", {
      cleanupFailureCount: result.cleanupFailureCount,
    });
  }
  return result;
};
