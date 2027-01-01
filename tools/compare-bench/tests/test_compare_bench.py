import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import harness
import report


class MeasureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        cls.work = Path(cls.directory.name)
        cls.measure = harness.build_measure(cls.work)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def sample(self, argv, output, timeout=30):
        case = harness.Case("case", "family", "title", [], {}, None)
        return harness.run_once(
            self.measure, case, lambda inputs, out: harness.Plan(argv, out / output, out / output),
            self.work / "run", False, timeout,
        )

    def test_reports_exit_code_and_captures_stdout(self):
        sample = self.sample(["/bin/sh", "-c", "echo hello; exit 3"], "out.txt")
        self.assertEqual(sample["exit"], 3)
        self.assertEqual(Path(sample["output"]).read_text(), "hello\n")

    def test_small_program_peak_memory_is_not_inflated_by_the_runner(self):
        ballast = bytearray(200 * 1024 * 1024)
        sample = self.sample(["/usr/bin/true"], "out.txt")
        self.assertLess(sample["peak_rss_bytes"], 20 * 1024 * 1024)
        del ballast

    def test_timeout_kills_the_process(self):
        sample = self.sample(["/bin/sleep", "20"], "out.txt", timeout=1)
        self.assertTrue(sample["timed_out"])
        self.assertLess(sample["wall_s"], 10)

    def test_linked_inputs_do_not_count_as_output(self):
        folder = self.work / "linked"
        folder.mkdir()
        source = self.work / "source.bin"
        source.write_bytes(b"input")
        os.link(source, folder / "source.bin")
        (folder / "made.bin").write_bytes(b"123")
        self.assertEqual(harness.output_bytes(folder), 3)

    def test_successful_command_without_output_is_a_failure(self):
        sample = self.sample(["/usr/bin/true"], "out.txt")
        self.assertIn("no output", harness.failure_of(sample))


class ReportTests(unittest.TestCase):
    def results(self):
        def item(median, detail="ok", peak=10):
            return {"status": "ok", "detail": detail, "median_s": median, "peak_rss_bytes": peak, "output_bytes": 1}

        return {
            "commit": "0" * 40,
            "host": {"cpu": "cpu", "logical_cpus": 1, "memory_bytes": 2**30, "system": "linux"},
            "versions": {},
            "cases": [{
                "id": "one", "family": "media", "title": "One", "note": "",
                "modes": {"default": {
                    "iqleb": item(2.0),
                    "other": item(1.0),
                    "shortcut": item(0.1, "LOSSY aac"),
                }},
            }],
        }

    def test_different_work_is_never_ranked_against_iqleb(self):
        tally = report.standings(self.results()["cases"], "default")
        self.assertEqual(tally["slower"], [("one", "other", 0.5)])

    def test_a_win_with_different_work_is_not_counted(self):
        case = self.results()["cases"][0]
        case["modes"]["default"]["iqleb"]["median_s"] = 0.5
        self.assertEqual(len(report.standings([case], "default")["fastest"]), 1)
        case["different_work"] = True
        self.assertEqual(report.standings([case], "default")["fastest"], [])

    def test_render_shows_where_iqleb_is_slower(self):
        text = report.render(report.publication(self.results(), None))
        self.assertIn("| one | other | 2.00x |", text)
        self.assertIn("fastest in 0 of 1", text)

    def test_render_shows_where_another_tool_writes_a_smaller_file(self):
        results = self.results()
        results["cases"][0]["modes"]["default"]["iqleb"]["output_bytes"] = 2048
        text = report.render(report.publication(results, None))
        self.assertIn("| one | other | 0 KiB | 2 KiB |", text)

    def test_render_lists_what_only_other_tools_could_convert(self):
        results = self.results()
        results["cases"][0]["modes"]["default"]["iqleb"] = {"status": "failed", "detail": "refused"}
        self.assertIn("| one | other |", report.render(report.publication(results, None)))

    def test_a_failure_in_one_mode_is_not_hidden_by_the_other(self):
        case = self.results()["cases"][0]
        case["modes"]["single"] = dict(case["modes"]["default"])
        case["modes"]["default"] = {"iqleb": {"status": "failed", "detail": "timed out"}}
        self.assertIn("all cores: FAILED: timed out; one core: ok", "\n".join(report.table(case)))

    def test_stale_repo_results_are_rejected(self):
        repo = {"git": {"commit": "1" * 40}, "host": {"cpu_model": "cpu", "logical_cpus": 1}, "workloads": [], "tools": {}}
        with self.assertRaises(ValueError):
            report.publication(self.results(), repo)

    def test_results_from_separate_runs_are_joined(self):
        first, second = self.results(), self.results()
        second["versions"] = {"other": "2"}
        joined = report.merged([first, second])
        self.assertEqual(len(joined["cases"]), 2)
        self.assertEqual(joined["versions"], {"other": "2"})
        second["commit"] = "1" * 40
        with self.assertRaises(ValueError):
            report.merged([first, second])

    def test_repo_harness_rows_are_read_by_workload_id(self):
        cases = report.rows_from_repo({"workloads": [{
            "id": "csv_to_jsonl", "tool": "iqleb", "threads_mode": "default", "status": "ok",
            "summary": {"median_wall_ms": 1500, "peak_rss_max_bytes": 1, "output_bytes": 2},
            "validation": {"details": "verified"},
        }]})
        self.assertEqual(cases[0]["id"], "csv_to_jsonl")
        self.assertEqual(cases[0]["modes"]["default"]["iqleb"]["median_s"], 1.5)

    def test_website_export_keeps_only_published_fields(self):
        data = self.results()
        data["iterations"] = 5
        data["host"]["kernel"] = "k"
        data["cases"][0]["modes"]["default"]["iqleb"]["command"] = "secret"
        exported = report.website(report.publication(data, None))
        self.assertNotIn("kernel", exported["host"])
        self.assertNotIn("command", exported["cases"][0]["modes"]["default"]["iqleb"])
        self.assertEqual(exported["cases"][0]["modes"]["default"]["iqleb"]["median_s"], 2.0)


if __name__ == "__main__":
    unittest.main()
