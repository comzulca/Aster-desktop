"""Verify the precise Tauri CLI 2.13.1 NSIS transform without running a PE."""

import argparse
import hashlib
import pathlib
import stat
import unittest

# Tauri CLI's bundle_project patches the first token, writes NSIS, then
# restores the unpatched build binary. Match its pinned transform exactly:
# https://github.com/tauri-apps/tauri/blob/e8a798648533627cda58889c09ec970a47e56dc8/crates/tauri-bundler/src/bundle.rs
UNBUNDLED = b"__TAURI_BUNDLE_TYPE_VAR_UNK"
NSIS = b"__TAURI_BUNDLE_TYPE_VAR_NSS"
MAX_BINARY = 256 * 1024 * 1024


def checked_nsis_digest(built: bytes, packed: bytes) -> str:
    if len(built) != len(packed) or not built:
        raise ValueError("Package application's byte count differs from the build.")
    if UNBUNDLED not in built:
        raise ValueError("Build binary lacks the reviewed Tauri marker.")
    if built.replace(UNBUNDLED, NSIS, 1) != packed:
        raise ValueError("Package application differs outside the exact Tauri NSIS transform.")
    return hashlib.sha256(packed).hexdigest()


def read_bounded(path: pathlib.Path) -> bytes:
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode) or not 0 < metadata.st_size <= MAX_BINARY:
        raise ValueError("Expected a normal, bounded nonempty application executable.")
    with path.open("rb") as stream:
        data = stream.read(MAX_BINARY + 1)
    if len(data) != metadata.st_size or len(data) > MAX_BINARY:
        raise ValueError("Application executable size changed while reading.")
    return data


class Regression(unittest.TestCase):
    def setUp(self) -> None:
        self.build = b"MZ:before:" + UNBUNDLED + b":after:" + UNBUNDLED + b":end"
        self.package = b"MZ:before:" + NSIS + b":after:" + UNBUNDLED + b":end"

    def test_accepts_only_tauri_nsis_transform(self) -> None:
        # The old SHA equality gate rejected this valid package.
        self.assertNotEqual(hashlib.sha256(self.build).digest(), hashlib.sha256(self.package).digest())
        self.assertEqual(checked_nsis_digest(self.build, self.package), hashlib.sha256(self.package).hexdigest())

    def test_rejects_same_length_edits_and_wrong_patch(self) -> None:
        for candidate in (
            self.build,  # omitted marker update
            self.package.replace(b"after", b"other"),  # unrelated bytes
            self.package.replace(UNBUNDLED, NSIS),  # a second marker is not patched
            self.build.replace(b":after:" + UNBUNDLED, b":after:" + NSIS),
            self.package.replace(NSIS, b"__TAURI_BUNDLE_TYPE_VAR_MSI"),
            self.package + b"!",
        ):
            with self.subTest(candidate=candidate):
                with self.assertRaises(ValueError):
                    checked_nsis_digest(self.build, candidate)

    def test_rejects_build_without_marker(self) -> None:
        with self.assertRaises(ValueError):
            checked_nsis_digest(b"unrelated binaries", b"unrelated binaries")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--built", type=pathlib.Path)
    parser.add_argument("--packed", type=pathlib.Path)
    options = parser.parse_args()
    if options.self_test:
        if options.built is not None or options.packed is not None:
            parser.error("--self-test does not accept executable paths.")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Regression)
        if not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful():
            raise SystemExit(1)
        return
    if options.built is None or options.packed is None:
        parser.error("Specify both --built and --packed.")
    try:
        built = read_bounded(options.built)
        packed = read_bounded(options.packed)
        digest = checked_nsis_digest(built, packed)
    except (OSError, ValueError) as error:
        raise SystemExit(f"Aster Desktop NSIS application verification failed: {error}") from error
    print(f"NSIS application identity verified: build_sha256={hashlib.sha256(built).hexdigest()} "
          f"packaged_sha256={digest}")


if __name__ == "__main__":
    main()
