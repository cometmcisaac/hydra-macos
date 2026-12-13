import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { isExternalStoragePath } from "./external-storage-path.ts";

describe("isExternalStoragePath", () => {
  it("detects macOS external volume paths", () => {
    assert.equal(
      isExternalStoragePath(
        "/Volumes/Comet's SSD/Windows/External Drive/drive_c/Games/Game.exe",
        "darwin"
      ),
      true
    );
  });

  it("detects the mount root itself", () => {
    assert.equal(isExternalStoragePath("/Volumes/External", "darwin"), true);
  });

  it("does not flag paths on the boot volume", () => {
    assert.equal(
      isExternalStoragePath("/Users/user/Games/Game.exe", "darwin"),
      false
    );
  });

  it("does not flag similarly named directories", () => {
    assert.equal(
      isExternalStoragePath("/VolumesBackup/Games/Game.exe", "darwin"),
      false
    );
  });

  it("detects Linux removable media mounts", () => {
    assert.equal(
      isExternalStoragePath("/media/user/disk/Game.exe", "linux"),
      true
    );
    assert.equal(isExternalStoragePath("/mnt/games/Game.exe", "linux"), true);
    assert.equal(
      isExternalStoragePath("/run/media/user/disk/Game.exe", "linux"),
      true
    );
  });

  it("does not flag Windows drive letters", () => {
    assert.equal(isExternalStoragePath("D:\\Games\\Game.exe", "win32"), false);
    assert.equal(isExternalStoragePath("C:\\Games\\Game.exe", "win32"), false);
  });

  it("does not flag empty paths", () => {
    assert.equal(isExternalStoragePath("", "darwin"), false);
  });
});
