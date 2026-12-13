import path from "node:path";

const POSIX_EXTERNAL_STORAGE_ROOTS = [
  "/Volumes",
  "/media",
  "/mnt",
  "/run/media",
];

/**
 * External volumes can be disconnected, spun down, or briefly unavailable
 * while a game is still installed. Treat paths on those mounts as
 * user-managed so library scans never forget an executable that lives there.
 */
export const isExternalStoragePath = (
  executablePath: string,
  platform: NodeJS.Platform = process.platform
): boolean => {
  if (platform === "win32" || !executablePath) return false;

  const normalizedPath = path.posix.resolve(executablePath);

  return POSIX_EXTERNAL_STORAGE_ROOTS.some(
    (root) => normalizedPath === root || normalizedPath.startsWith(`${root}/`)
  );
};
