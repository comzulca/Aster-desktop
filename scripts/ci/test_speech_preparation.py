"""Offline regression checks for speech resource preparation."""

import hashlib
import io
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit


speech = runpy.run_path(str(Path(__file__).resolve().parents[1] / "prepare-speech.py"))


class SpeechPreparationTests(unittest.TestCase):
    def test_expired_archive_redirect_retries_original_url_once_without_cache(self):
        payload = b"pinned synthetic archive"
        response = io.BytesIO(payload)
        response.url = "https://release-assets.githubusercontent.com/example"
        archive = speech["ARCHIVE"]
        expired = HTTPError(response.url, 618, "jwt:expired", {}, io.BytesIO())
        with patch("urllib.request.urlopen", side_effect=[expired, response]) as open_url:
            result = speech["download"](archive, len(payload), hashlib.sha256(payload).hexdigest())
        self.assertEqual(result, payload)
        first, second = open_url.call_args_list
        self.assertEqual(first.args, (archive,))
        retry = second.args[0]
        self.assertEqual(retry.full_url.split("?", 1)[0], archive)
        nonce = parse_qs(urlsplit(retry.full_url).query)["aster_cache_bust"][0]
        self.assertRegex(nonce, r"^[0-9a-f]{32}$")
        self.assertEqual(retry.get_header("Cache-control"), "no-cache")
        self.assertEqual(second.kwargs, {"timeout": 120})
        self.assertTrue(expired.fp.closed)

    def test_expired_retry_is_bounded_and_only_for_the_pinned_github_archive(self):
        archive = speech["ARCHIVE"]
        for url, code, expected_attempts in ((archive, 618, 2), (archive, 404, 1),
                                              (speech["URLS"][speech["MODEL"]], 618, 1)):
            with self.subTest(url=url, code=code):
                errors = [HTTPError("https://release-assets.githubusercontent.com/example",
                                    code, "fixture", {}, io.BytesIO()) for _ in range(expected_attempts)]
                with patch("urllib.request.urlopen", side_effect=errors) as open_url:
                    with self.assertRaises(HTTPError) as error:
                        speech["download"](url, 1, "0" * 64)
                self.assertIs(error.exception, errors[-1])
                self.assertEqual(open_url.call_count, expected_attempts)
                errors[-1].close()

    def test_archive_retry_does_not_bypass_integrity_or_protocol_checks(self):
        archive = speech["ARCHIVE"]
        expected = b"pinned synthetic archive"
        for payload, final_url, message in (
            (b"x" * len(expected), "https://release-assets.githubusercontent.com/example", "SHA-256"),
            (expected + b"x", "https://release-assets.githubusercontent.com/example", "length"),
            (expected, "http://example.invalid/asset", "protocol"),
        ):
            with self.subTest(message=message):
                expired = HTTPError("https://release-assets.githubusercontent.com/example",
                                    618, "fixture", {}, io.BytesIO())
                response = io.BytesIO(payload)
                response.url = final_url
                with patch("urllib.request.urlopen", side_effect=[expired, response]) as open_url:
                    with self.assertRaisesRegex(ValueError, message):
                        speech["download"](archive, len(expected), hashlib.sha256(expected).hexdigest())
                self.assertEqual(open_url.call_count, 2)

    def test_integrity_failure_without_http_error_is_not_retried(self):
        response = io.BytesIO(b"x")
        response.url = "https://release-assets.githubusercontent.com/example"
        with patch("urllib.request.urlopen", return_value=response) as open_url:
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                speech["download"](speech["ARCHIVE"], 1, "0" * 64)
        self.assertEqual(open_url.call_count, 1)

    def test_probe_and_inventory_reject_linked_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            payload = root / "payload"
            (payload / "speech").mkdir(parents=True)
            alias = root / "alias"
            alias.symlink_to(payload, target_is_directory=True)
            for folder in (alias, alias / "speech"):
                with self.subTest(folder=folder):
                    with self.assertRaisesRegex(ValueError, "Symlinks|Reparse"):
                        speech["probe"](folder)
                    with self.assertRaisesRegex(ValueError, "Symlinks|Reparse"):
                        speech["payload_inventory"](folder, "0" * 40, "0" * 64)

    def test_failed_publication_preserves_existing_file_and_removes_temporary(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            target = folder / "resource"
            target.write_bytes(b"original")
            with patch("os.replace", side_effect=PermissionError), self.assertRaises(PermissionError):
                speech["publish_bytes"](target, b"replacement")
            self.assertEqual(target.read_bytes(), b"original")
            self.assertEqual(list(folder.iterdir()), [target])
            speech["publish_bytes"](target, b"replacement")
            self.assertEqual(target.read_bytes(), b"replacement")


if __name__ == "__main__":
    unittest.main()
