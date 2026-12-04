"""Verify Aster's exact current-user NSIS prerequisite contract without Windows."""

import hashlib
import json
from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[2]
TAURI = ROOT / "src-tauri"
UPSTREAM_SHA256 = "d00089d3b1a2c4a30d7b6e098079100cb8f25e980f84d4515aca4597b95e967d"
ATTRIBUTION = (
    "; Modified from Tauri CLI 2.12.6 (Tauri Contributors, Apache-2.0); "
    "see docs/BUILDING.md.\n"
)
ON_INIT_INSERT = (
    "  ; Aster prerequisite: fail before the maintenance page can remove an old installation.\n"
    "  !insertmacro ASTER_WEBVIEW2_PREREQUISITE\n"
)


UPGRADE_PROMPT_VAR = "Var ExistingVersionKind\n"
UPGRADE_PROMPT_COPY = (
    "    ; Tauri CLI 2.13 language files use this name; older files still read $R4.\n"
    "    StrCpy $ExistingVersionKind $R4\n"
)


COLLISION_GUARDS = {
    phase: (
        "  ; Keep other Aster installations intact even with a custom /D directory.\n"
        f'  IfFileExists "$INSTDIR\\aster-desktop2.exe" 0 {phase.lower()}_separate_product\n'
        '  DetailPrint "ASTER-WRONGBUNDLE: This directory belongs to Aster Desktop 2."\n'
        '  MessageBox MB_OK|MB_ICONSTOP "Choose a directory separate from Aster Desktop 2." /SD IDOK\n'
        "  SetErrorLevel 12\n"
        "  Quit\n"
        f"  {phase.lower()}_separate_product:\n"
    )
    for phase in ("Install", "Uninstall")
}


class PrerequisiteSource(unittest.TestCase):
    def setUp(self):
        self.config = json.loads((TAURI / "tauri.conf.json").read_text(encoding="utf-8"))
        self.windows = self.config["bundle"]["windows"]
        self.nsis = self.windows["nsis"]

    def test_no_setup_runtime_download_or_elevation(self):
        self.assertEqual(self.config["bundle"]["targets"], ["nsis"])
        self.assertEqual(self.windows["webviewInstallMode"], {"type": "skip"})
        self.assertNotIn("minimumWebview2Version", self.windows)
        self.assertEqual(self.nsis["installMode"], "currentUser")
        self.assertEqual(self.nsis["installerHooks"], "windows/webview2-prerequisite.nsh")
        self.assertEqual(self.nsis["template"], "windows/installer.nsi")

    def test_only_reviewed_installer_changes(self):
        template = (TAURI / self.nsis["template"]).read_text(encoding="utf-8")
        self.assertTrue(template.startswith(ATTRIBUTION))
        self.assertEqual(template.count(ON_INIT_INSERT), 1)
        self.assertIn(ON_INIT_INSERT, template.split("Function .onInit\n")[1].split("FunctionEnd")[0])
        original = template.removeprefix(ATTRIBUTION).replace(ON_INIT_INSERT, "", 1)
        for phase, guard in COLLISION_GUARDS.items():
            self.assertEqual(template.count(guard), 1)
            self.assertTrue(template.split(f"Section {phase}\n", 1)[1].startswith(guard))
            original = original.replace(guard, "", 1)
        for reviewed in (UPGRADE_PROMPT_VAR, UPGRADE_PROMPT_COPY):
            self.assertEqual(template.count(reviewed), 1)
            original = original.replace(reviewed, "", 1)
        self.assertEqual(hashlib.sha256(original.encode("utf-8")).hexdigest(), UPSTREAM_SHA256)

    def test_upgrade_prompt_keeps_both_tauri_language_contracts(self):
        template = (TAURI / self.nsis["template"]).read_text(encoding="utf-8")
        page = template.split("Function PageReinstall\n", 1)[1].split("FunctionEnd", 1)[0]
        self.assertIn(UPGRADE_PROMPT_VAR, template.split("Function PageReinstall\n", 1)[0])
        self.assertIn('StrCpy $R4 "$(older)"', page)
        self.assertIn('StrCpy $R4 "$(unknown)"', page)
        same_version, upgrade = page.split("${ElseIf} $R0 = 1", 1)
        upgrade = upgrade.split("${ElseIf} $R0 = -1", 1)[0]
        self.assertIn(UPGRADE_PROMPT_COPY + '    StrCpy $R1 "$(olderOrUnknownVersionInstalled)"', upgrade)
        self.assertIn('StrCpy $R1 "$(alreadyInstalledLong)"', same_version)
        self.assertNotIn("$ExistingVersionKind", same_version)

    def test_primary_bundle_keeps_existing_windows_identity(self):
        self.assertEqual(self.config["identifier"], "com.comzulca.aster-desktop")
        self.assertEqual(self.config["productName"], "Aster Desktop")
        self.assertNotIn("mainBinaryName", self.config)

    def test_failure_paths_quit_even_silent_before_success(self):
        hook = (TAURI / self.nsis["installerHooks"]).read_text(encoding="utf-8")
        for condition in ('${If} $R7 == ""', '${If} $R8 != 0'):
            self.assertIn(condition, hook)
        for message, code in (("ASTER-WEBVIEW2-MISSING", 10), ("ASTER-WEBVIEW2-UNUSABLE", 11)):
            branch = hook.split('DetailPrint "' + message, 1)[1].split("${EndIf}", 1)[0]
            self.assertIn("/SD IDOK", branch)
            self.assertIn(f"SetErrorLevel {code}\n    Quit\n", branch)
        self.assertIn('File /oname=aster-webview2-preflight.exe "${MAINBINARYSRCPATH}"', hook)
        self.assertIn('ExecWait \'"$PLUGINSDIR\\aster-webview2-preflight.exe" --aster-webview2-preflight\' $R8', hook)
        self.assertLess(hook.index("ExecWait"), hook.index("ASTER-WEBVIEW2-READY"))


if __name__ == "__main__":
    unittest.main()
