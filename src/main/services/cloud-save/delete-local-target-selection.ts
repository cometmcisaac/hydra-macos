interface SharedPathSourceFile {
  absolutePath: string;
}

/**
 * Entry IDs requested for local deletion whose absolute path is also claimed
 * by a source file that is not being deleted. One disk file can be claimed
 * by several snapshot identities (a current manifest rule plus a legacy
 * identity observed for the same target); deleting it for one identity
 * would silently destroy the file the surviving identity still tracks.
 * Those requested entries must be skipped instead.
 */
export const collectSharedPathDeleteExclusions = <
  TSource extends SharedPathSourceFile,
>({
  sourceFiles,
  requestedEntryIds,
  entryIdOf,
  pathKeyOf,
}: {
  sourceFiles: readonly TSource[];
  requestedEntryIds: ReadonlySet<string>;
  entryIdOf: (sourceFile: TSource) => string;
  pathKeyOf: (absolutePath: string) => string;
}): Set<string> => {
  const survivingPaths = new Set(
    sourceFiles
      .filter((file) => !requestedEntryIds.has(entryIdOf(file)))
      .map((file) => pathKeyOf(file.absolutePath))
  );
  if (survivingPaths.size === 0) return new Set();
  return new Set(
    sourceFiles
      .filter(
        (file) =>
          requestedEntryIds.has(entryIdOf(file)) &&
          survivingPaths.has(pathKeyOf(file.absolutePath))
      )
      .map((file) => entryIdOf(file))
  );
};
