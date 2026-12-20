"""Shared -InstallDir regression tests for tools/install.ps1 + uninstall.ps1.

The functional checks live in test_install_scripts.ps1 (dot-sources the
scripts' helpers; Windows PowerShell 5.1 / pwsh 7, incl. Linux pwsh). PATH
behaviour there is tested against stubbed Get-UserPath/Set-UserPath fakes,
so this wrapper must never let the opt-in real-registry end-to-end section
run: it explicitly removes MAXTOKENS_RUN_E2E_INSTALL_TESTS from the
inherited environment (CI sets it itself, only on its disposable runner).
"""

import os
import shutil
import subprocess
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("test_install_scripts.ps1")


class TestInstallScripts(unittest.TestCase):
    def test_shared_installdir_regressions(self):
        exe = shutil.which("pwsh") or shutil.which("powershell")
        if not exe:
            self.skipTest("no PowerShell host (pwsh/powershell) available")
        env = {k: v for k, v in os.environ.items() if k != "MAXTOKENS_RUN_E2E_INSTALL_TESTS"}
        result = subprocess.run(
            [exe, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(SCRIPT)],
            capture_output=True,
            text=True,
            timeout=300,
            env=env,
        )
        self.assertEqual(
            result.returncode,
            0,
            f"test_install_scripts.ps1 failed:\n{result.stdout}\n{result.stderr}",
        )
        self.assertIn("checks passed", result.stdout)


if __name__ == "__main__":
    unittest.main()
