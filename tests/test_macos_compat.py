"""The macOS minimum-version checker's parsing and rules, from ``otool`` output."""

import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "macos_compat", ROOT / "tools" / "macos_compat.py"
)
macos_compat = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(macos_compat)

BUILD_VERSION = """Load command 9
      cmd LC_BUILD_VERSION
  cmdsize 32
 platform 1
    minos 10.15
      sdk 15.0
   ntools 1
"""
OLD_COMMAND = """Load command 9
      cmd LC_VERSION_MIN_MACOSX
  cmdsize 24
  version 10.9
      sdk 10.15
"""
LIBS = """/System/Library/Frameworks/Metal.framework/Versions/A/Metal (compatibility version 1.0.0, current version 1.0.0)
/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1311.100.3)
"""


class ParsingTests(unittest.TestCase):
    def test_build_version(self):
        self.assertEqual(
            macos_compat.parse_minos(BUILD_VERSION),
            [("LC_BUILD_VERSION", 1, "10.15")],
        )

    def test_old_minimum_command(self):
        self.assertEqual(
            macos_compat.parse_minos(OLD_COMMAND),
            [("LC_VERSION_MIN_MACOSX", None, "10.9")],
        )

    def test_frameworks(self):
        self.assertEqual(macos_compat.parse_frameworks(LIBS), {"Metal"})

    def test_versions_compare_as_numbers(self):
        self.assertLess(
            macos_compat.version_tuple("10.9"),
            macos_compat.version_tuple("10.15"),
        )
        self.assertLess(
            macos_compat.version_tuple("10.15.7"),
            macos_compat.version_tuple("11.0"),
        )
        self.assertEqual(
            macos_compat.version_tuple("10.15"), macos_compat.version_tuple("10.15.0")
        )
        self.assertEqual(macos_compat.version_text((10, 15, 0)), "10.15")
        self.assertEqual(macos_compat.version_text((10, 15, 7)), "10.15.7")


class RuleTests(unittest.TestCase):
    maximum = macos_compat.version_tuple("10.15.7")

    def inspect(self, listing=BUILD_VERSION, libraries=LIBS):
        return macos_compat.inspect("x86_64", listing, libraries, self.maximum)

    def test_catalina_build_is_accepted(self):
        self.assertEqual(self.inspect(), [])

    def test_equal_minimum_with_patch_is_accepted(self):
        listing = BUILD_VERSION.replace("minos 10.15", "minos 10.15.7")
        self.assertEqual(self.inspect(listing), [])

    def test_newer_minimum_is_refused(self):
        listing = BUILD_VERSION.replace("minos 10.15", "minos 11.0")
        problems = self.inspect(listing)
        self.assertEqual(len(problems), 1)
        self.assertIn("needs macOS 11.0", problems[0])

    def test_old_minimum_command_is_checked_too(self):
        problems = self.inspect(OLD_COMMAND)
        self.assertEqual(problems, [])

    def test_missing_minimum_is_refused(self):
        problems = self.inspect("Load command 1\n      cmd LC_SEGMENT_64\n")
        self.assertEqual(len(problems), 1)
        self.assertIn("minimum macOS is unknown", problems[0])

    def test_another_platform_is_refused(self):
        listing = BUILD_VERSION.replace("platform 1", "platform 7")
        problems = self.inspect(listing)
        self.assertEqual(len(problems), 1)
        self.assertIn("not macOS", problems[0])

    def test_framework_from_a_later_release_is_refused(self):
        libraries = LIBS + (
            "/System/Library/Frameworks/ScreenCaptureKit.framework/Versions/A/"
            "ScreenCaptureKit (compatibility version 1.0.0)\n"
        )
        problems = self.inspect(libraries=libraries)
        self.assertEqual(len(problems), 1)
        self.assertIn("ScreenCaptureKit", problems[0])

    def test_catalina_frameworks_are_accepted(self):
        libraries = LIBS + (
            "/System/Library/Frameworks/SwiftUI.framework/Versions/A/SwiftUI"
            " (compatibility version 1.0.0)\n"
        )
        self.assertEqual(self.inspect(libraries=libraries), [])


if __name__ == "__main__":
    unittest.main()
