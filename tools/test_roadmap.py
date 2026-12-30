"""Exercise plan parsing and the exact scope of a simulated Projects update."""
import unittest

import roadmap


class RoadmapTests(unittest.TestCase):
    def setUp(self):
        self.md = (roadmap.ROOT / "ROADMAP.md").read_text(encoding="utf-8")
        self.rows = roadmap.plan(self.md)
        self.items = [
            {"content": {"url": f"https://github.com/mathmart-AI/Sentinel/issues/{n}",
                         "title": title}, "start": {"date": start}, "end": {"date": end}}
            for n, (title, start, end) in self.rows.items()
        ]
        self.project = {"closed": False, "title": roadmap.PROJECT_NAME,
                        "a": {"dataType": "DATE"}, "b": {"dataType": "DATE"},
                        "items": {"nodes": self.items}}

    def test_calendar_and_table_match(self):
        self.assertEqual(len(self.rows), 13)
        start = self.rows["1"][1]
        with self.assertRaises(ValueError):
            roadmap.plan(self.md.replace(start, "2099-12-31"))
        with self.assertRaises(ValueError):
            roadmap.plan(self.md.replace("/issues/3)", "/issues/4)"))

    def test_active_cycle_rejects_unplanned_targets_and_duplicate_bars(self):
        for bad_plan in (
            self.md.replace("/issues/33)", "/issues/888)"),
            self.md.replace("[6.5 ·", "[7.0 ·"),
            self.md.replace("v70, ", "v71, "),
            self.md + "\n    Duplicate :done, v65, 2027-01-01, 2027-01-02\n",
        ):
            with self.assertRaises(ValueError):
                roadmap.plan(bad_plan)

    def test_completed_flags_preserve_dates_and_validate_the_same_ids(self):
        pending = self.md.replace(":done, v", ":v")
        self.assertEqual(roadmap.plan(pending), self.rows)
        done = pending.replace(":v", ":done, v")
        self.assertEqual(roadmap.plan(done), self.rows)
        with self.assertRaises(ValueError):
            roadmap.plan(done.replace("done, v58,", "done, v59,"))
        with self.assertRaises(ValueError):
            roadmap.plan(done.replace(self.rows["1"][1], "2099-12-31"))

    def test_only_changed_dates_in_this_project(self):
        self.assertEqual(roadmap.changes(self.project, self.rows), [])
        items = dict(zip(self.rows, self.items, strict=True))
        items["33"]["start"] = None
        items["35"]["end"] = None
        commands = roadmap.changes(self.project, self.rows)
        self.assertEqual(len(commands), 2)
        for command, item in zip(commands, [items["33"], items["35"]], strict=True):
            self.assertEqual(command[:5], ["project", "item-edit", "2", "--owner", "mathmart-AI"])
            self.assertEqual(command[5:7], ["--url", item["content"]["url"]])
        self.assertEqual(commands[0][-3:], ["Début", "--date", self.rows["33"][1]])
        self.assertEqual(commands[1][-3:], ["Fin prévue", "--date", self.rows["35"][2]])

    def test_wrong_project_or_items_rejected_before_writing(self):
        for state in ({"closed": True}, {"title": "Another project"}, {"a": None},
                      {"b": {"dataType": "TEXT"}}):
            with self.assertRaises(ValueError):
                roadmap.changes({**self.project, **state}, self.rows)
        self.items[0]["content"]["url"] = "https://github.com/mathmart-AI/Other/issues/1"
        with self.assertRaises(ValueError):
            roadmap.changes(self.project, self.rows)


if __name__ == "__main__":
    unittest.main()
