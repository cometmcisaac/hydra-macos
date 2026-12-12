import type { CloudSaveRule, RestoreManifestFile } from "@types";

import { isEmulatorSaveRawPath } from "./emulator-provider-identity.js";

// Custom paths are intentionally excluded: a remote custom location must be
// bound to a confirmed local destination on this device before any target
// resolution or restore may use it. Emulator saves resolve through their
// provider-specific destination bindings instead.
const CUSTOM_PATH_PREFIX = "<custom>";

type RemoteResolutionRule = Pick<
  CloudSaveRule,
  "kind" | "rawPath" | "source" | "preferredPath" | "when"
>;

const normalizeRulePath = (value: string) =>
  value.replaceAll("\\", "/").normalize("NFC");

// Mirrors the native manifest rule classification (infer_rule_kind), so a
// pattern uploaded under an older manifest resolves with the same semantics
// it was captured with.
export const inferRemoteSnapshotRuleKind = (
  rawPath: string
): "file" | "dir" => {
  if (/[*?[\]{}]/.test(rawPath)) return "file";
  if (rawPath.endsWith("/")) return "dir";
  const baseName = rawPath.split("/").pop() ?? "";
  return baseName.includes(".") ? "file" : "dir";
};

/**
 * Resolution-only rules for remote files whose rawPath is absent from the
 * current save manifest (for example a pattern that existed when the remote
 * snapshot was uploaded but has since been replaced by a narrower rule).
 *
 * Without these rules the native resolver can only answer
 * "blocked-rule-unavailable", which leaves the snapshot permanently partial:
 * the files are neither enumerated locally under the obsolete identity nor
 * restorable, and no sync action can ever clear them. Deriving the rule from
 * the snapshot's own pattern lets the resolver determine each file's target;
 * local enumeration is unaffected and still uses only current rules.
 */
export const buildRemoteSnapshotResolutionRules = (
  remoteFiles: readonly Pick<RestoreManifestFile, "rawPath">[],
  approvedRules: readonly Pick<CloudSaveRule, "rawPath">[]
): RemoteResolutionRule[] => {
  const knownRawPaths = new Set(
    approvedRules.map((rule) => normalizeRulePath(rule.rawPath))
  );
  const rules: RemoteResolutionRule[] = [];
  for (const rawPath of new Set(remoteFiles.map((file) => file.rawPath))) {
    if (knownRawPaths.has(normalizeRulePath(rawPath))) continue;
    if (rawPath.startsWith(CUSTOM_PATH_PREFIX)) continue;
    if (isEmulatorSaveRawPath(rawPath)) continue;
    rules.push({
      kind: inferRemoteSnapshotRuleKind(rawPath),
      rawPath,
      source: "remote-snapshot",
      when: [],
    });
  }
  return rules.sort((left, right) => left.rawPath.localeCompare(right.rawPath));
};
