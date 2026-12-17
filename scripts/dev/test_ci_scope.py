from pathlib import Path
import sys
import unittest

from ci_scope import SCENES, SMOKE, scope

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "apps/desktop/preview"))
from capture import capture_plan


class ScopeTests(unittest.TestCase):
    def test_only_documentation_skips_compilation(self):
        docs = ["README.md", "docs/linux.md"]
        self.assertEqual(scope(docs)["docs"], "true")
        self.assertEqual(scope(docs + ["crates/caelum-core/src/lib.rs"])["docs"], "false")
        self.assertEqual(scope([])["package"], "true")

    def test_package_changes_always_exercise_release_paths(self):
        for path in ("scripts/release/package_linux_assets.sh", "apps/desktop/Cargo.toml",
                     "Cargo.lock", "apps/desktop/src/lifecycle/linux.rs",
                     "crates/caelum-core/src/updates/installation/restart.rs",
                     ".github/workflows/linux-desktop.yml"):
            with self.subTest(path=path):
                self.assertEqual(scope(["README.md", path])["package"], "true")

    def test_sidebar_and_settings_cover_both_areas_without_packaging(self):
        checks = scope(["apps/desktop/src/live/sidebar/row.rs", "apps/desktop/src/settings.rs"])
        self.assertEqual(checks["package"], "false")
        labels = checks["previews"].split()
        self.assertTrue({"home", "sidebar-chats", "providers"}.issubset(labels))
        self.assertNotIn("mermaid", labels)
        self.assertEqual(scope(["crates/caelum-core/src/lib.rs"])["previews"], "")

    def test_selected_scenes_exist_in_catalogue(self):
        labels = set(SMOKE).union(*SCENES.values())
        self.assertEqual(len(capture_plan("desktop", Path("out"), labels)), 4 * len(labels))
