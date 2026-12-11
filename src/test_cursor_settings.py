"""Settings validation/persistence tests without importing camera/GStreamer."""
import ast, json, logging, math, os, tempfile, threading, time, unittest
from pathlib import Path

SOURCE = Path(__file__).with_name("tinker_ai_server.py")


class SettingsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        nodes = ast.parse(SOURCE.read_text(encoding="utf-8-sig")).body
        nodes = [
            n
            for n in nodes
            if isinstance(n, (ast.FunctionDef, ast.ClassDef))
            and n.name in ("validate_settings", "ControlBuffer")
            or isinstance(n, ast.Assign)
            and any(
                isinstance(t, ast.Name) and t.id == "DEFAULT_SETTINGS"
                for t in n.targets
            )
        ]
        self.ns = dict(
            json=json,
            logging=logging,
            math=math,
            os=os,
            threading=threading,
            time=time,
            SETTINGS_PATH=os.path.join(self.temp.name, "controller.json"),
        )
        exec(
            compile(ast.Module(body=nodes, type_ignores=[]), str(SOURCE), "exec"),
            self.ns,
        )
        self.control = self.ns["ControlBuffer"]()
        self.owner = "a" * 32

    def settings(self):
        return dict(self.ns["DEFAULT_SETTINGS"])

    def apply(self, s):
        self.control.action({"action": "settings", "owner": self.owner, "settings": s})

    def test_round_trip_and_generation(self):
        s = self.settings()
        s["smoothing"] = 0.4
        before = self.control.snapshot()["generation"]
        self.apply(s)
        self.assertEqual(self.control.snapshot()["settings"], s)
        self.assertGreater(self.control.snapshot()["generation"], before)
        self.assertFalse(self.control.snapshot()["requested"])
        self.assertEqual(self.ns["ControlBuffer"]().settings, s)

    def test_rejects_invalid_without_mutation(self):
        before = self.control.snapshot()
        for key, value in [
            ("left", 0.95),
            ("top", float("nan")),
            ("mirror", 1),
            ("drag_delay_ms", True),
            ("smoothing", 0),
            ("pinch_on", 0.5),
            ("pinch_off", 0.7),
        ]:
            s = self.settings()
            s[key] = value
            with self.assertRaises(ValueError):
                self.apply(s)
        self.assertEqual(self.control.snapshot()["settings"], before["settings"])
        self.assertEqual(self.control.snapshot()["generation"], before["generation"])

    def test_requires_disabled_control(self):
        self.control.client_heartbeat()
        self.control.action({"action": "arm", "owner": self.owner})
        with self.assertRaises(RuntimeError):
            self.apply(self.settings())
        self.control.action({"action": "disarm", "owner": self.owner})
        self.apply(self.settings())

    def test_old_settings_are_migrated(self):
        s = self.settings()
        del s["pinch_on"]
        del s["pinch_off"]
        Path(self.ns["SETTINGS_PATH"]).write_text(json.dumps(s), encoding="utf-8")
        self.assertEqual(self.ns["ControlBuffer"]().settings, self.settings())

    def test_invalid_saved_file_falls_back(self):
        Path(self.ns["SETTINGS_PATH"]).write_text("{bad json", encoding="utf-8")
        self.assertEqual(self.ns["ControlBuffer"]().settings, self.settings())


if __name__ == "__main__":
    unittest.main()
