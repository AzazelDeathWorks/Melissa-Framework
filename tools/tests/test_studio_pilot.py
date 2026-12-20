"""Offline control solutions. Execute only this generator's trusted fixture code."""
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import studio_pilot as pilot
from harness_lab import read, tree

DIGEST = "87430d2141996a7f5d22d91fce406ee03915039fc115b980562ac5d5cb8cb588"
SOLUTIONS = {
    "tr-month": {"solution.py": """def solve(s):
    months = "ocak şubat mart nisan mayıs haziran temmuz ağustos eylül ekim kasım aralık".split()
    key = s.strip().translate(str.maketrans("Iİ", "ıi")).lower()
    return months.index(key)+1 if key in months else 0
"""},
    "page-count": {"solution.py": "def solve(pair): return -(-pair[0] // pair[1])"},
    "day-offset": {"solution.py": "def solve(s): return s // 86400"},
    "time-rollup": {
        "duration.py": "def seconds(s):\n    m,t=map(int,s.split(':'))\n    return m*60+t",
        "solution.py": "from duration import seconds\ndef solve(rows): return sum(map(seconds,rows))",
    },
    "basket": {
        "money.py": "def subtotal(row): return row[0]*row[1]",
        "solution.py": "from money import subtotal\ndef solve(rows): return sum(map(subtotal,rows))",
    },
    "label-index": {
        "labels.py": "def clean(s): return s.strip().lower()",
        "solution.py": "from labels import clean\ndef solve(rows): return list(dict.fromkeys(filter(None,map(clean,rows))))",
    },
    "test-boundary": {"tests.py": "def check(fn): return not fn(17) and fn(18) and fn(19)"},
    "test-absolute": {"tests.py": "def check(fn): return all(fn(x)==abs(x) for x in (-2,0,1))"},
    "review-limit": {"solution.py": "def solve(k): return dict(line=3,reason='boundary',input=10,expected=True,actual=False)[k]"},
    "review-round": {"solution.py": "def solve(k): return dict(line=2,reason='rounding',input=1,expected=1,actual=0)[k]"},
    "clock": {"solution.py": "def solve(s): return f'{s//3600:02}:{s//60%60:02}:{s%60:02}'"},
    "adjacent": {"solution.py": "from itertools import groupby\ndef solve(xs): return [[k,len(list(g))] for k,g in groupby(xs)]"},
}


def outcomes(folder, checks):
    for check in checks:
        data = subprocess.check_output(
            [sys.executable, "-E", "-s", "-B", "main.py", json.dumps(check["input"])],
            cwd=folder, timeout=5)
        yield json.dumps(json.loads(data), sort_keys=True) == json.dumps(check["expected"], sort_keys=True)


class StudioPilot(unittest.TestCase):
    def test_frozen_cases_are_stable_and_have_no_live_authorization(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for folder in ["one", "two"]:
                manifest = pilot.build(root / folder, 100_000)
                self.assertEqual(manifest["suite_sha256"], DIGEST)
                self.assertEqual(manifest["authorized_spend_micro_usd"], 0)
                self.assertEqual(len(manifest["cases"]), 12)
                self.assertEqual(len(manifest["categories"]), 5)
            self.assertRaises(FileExistsError, pilot.build, root / "one", 100_000)
            self.assertRaises(ValueError, pilot.build, root / "bad", 0)

    def test_defaults_fail_reference_solutions_pass_and_protected_files_stay_unchanged(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "cases"
            manifest = pilot.build(root, 100_000)
            for case in manifest["cases"]:
                with self.subTest(key=case["id"]):
                    recipe = read(root / case["recipe"])
                    original = root / case["source"]
                    patched = original.parent / "reference"
                    shutil.copytree(original, patched)
                    edits = SOLUTIONS[case["id"]]
                    self.assertEqual(set(edits), set(recipe["writable_paths"]))
                    self.assertTrue(set(edits).isdisjoint(recipe["protected_paths"]))
                    for name, content in edits.items():
                        (patched / name).write_text(content, encoding="utf-8")
                    base = tree(original)
                    actual = tree(patched)
                    for path in recipe["protected_paths"]:
                        self.assertEqual(base[path], actual[path])
                    for group in ["development_checks", "checks"]:
                        checks = recipe[group]
                        self.assertTrue(checks)
                        self.assertFalse(all(outcomes(original, checks)))
                        self.assertFalse(any(outcomes(root / case["negative"], checks)))
                        self.assertTrue(all(outcomes(patched, checks)))
