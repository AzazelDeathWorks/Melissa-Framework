#!/usr/bin/env python3
"""Prepare the local 12-task Studio pilot. No model, network or campaign execution.

Keep the generator and the generated parent directory outside the workspace
given to an agent. These are reproducible engineering fixtures, not a secret
holdout for publishing comparative claims.
"""
import argparse
import json
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from harness_lab import digest, write


@dataclass(frozen=True)
class Case:
    key: str
    category: str
    goal: str
    files: dict
    writable: tuple
    examples: tuple


def case(key, category, goal, code, examples, fixed=None):
    writable = tuple(code)
    files = dict(code)
    files.update(fixed or {})
    files["main.py"] = (
        "import json, sys\nfrom solution import solve\n"
        "print(json.dumps(solve(json.loads(sys.argv[1])), ensure_ascii=False))\n"
    )
    files["TASK.md"] = "# " + key + "\n\n" + goal + "\n"
    return Case(key, category, goal, files, writable, tuple(examples))


def review(key, goal, source, line, reason, example):
    # The review cannot modify the project under inspection. Reports provide
    # a line, a reason code and a minimal counterexample with expected output.
    return case(key, "review",
                goal + " İncelenen dosyaya dokunma. solution.py içindeki solve alan adına göre "
                "line (1 tabanlı), reason, input, expected ve actual değerlerini döndürsün. "
                "En küçük negatif olmayan tam sayı karşı örneğini kullan.",
                {"solution.py": "def solve(field):\n    return None\n"},
                [("line", line), ("input", example[0]), ("reason", reason),
                 ("expected", example[1]), ("actual", example[2])],
                {"subject.py": source})


def tests(key, goal, functions):
    # Judge the authored tests by whether they distinguish valid alternative
    # implementations from mutants. The function under test is passed directly.
    selector = "def select(i):\n    return [\n" + "".join(
        "        lambda n: " + f + ",\n" for f, _ in functions) + "    ][i]\n"
    return case(key, "test",
                "tests.py içinde check(fn) yaz. " + goal +
                " Doğru fonksiyonlar için True, açıklamaya aykırı olanlar için False döndür. "
                "Yalnızca fonksiyonu çağırarak davranışını test et.",
                {"tests.py": "def check(fn):\n    return True\n"},
                [(i, ok) for i, (_, ok) in enumerate(functions)],
                {"solution.py": "from tests import check\nfrom variants import select\n\n"
                                "def solve(i):\n    return check(select(i))\n",
                 "variants.py": selector})


CASES = (
    case("tr-month", "bug",
         "Türkçe ay adını 1-12 arasındaki numarasına çevir. Çevre boşluklarına ve Türkçe "
         "büyük/küçük harflere duyarsız ol. Geçersiz ay için 0 döndür.",
         {"solution.py": "def solve(s):\n    return 3 if s == 'Mart' else 0\n"},
         [("Mart", 3), ("ARALIK", 12), (" NİSAN ", 4), ("Şubat", 2),
          ("Mayıs", 5), ("ekim", 10), ("yok", 0)]),
    case("page-count", "bug", "Girdi [kayıt sayısı, sayfa boyutu]. Kısmi sayfaları da say. "
         "Boyut pozitiftir. Büyük sayılarda kesin tam sayı aritmetiği kullan.",
         {"solution.py": "def solve(pair):\n    n, size = pair\n    return n // size\n"},
         [([12, 4], 3), ([13, 4], 4), ([0, 5], 0), ([1, 20], 1),
          ([9007199254740993, 2], 4503599627370497)]),
    case("day-offset", "bug", "Unix saniyesini UTC gün numarasına dönüştür. Epoch öncesini de destekle.",
         {"solution.py": "def solve(seconds):\n    return int(seconds / 86400)\n"},
         [(0, 0), (-1, -1), (-86401, -2), (-86400, -1), (86399, 0), (86400, 1)]),
    case("time-rollup", "multi",
         "duration.py, dakika:saniye girdisini saniyeye çevirmeli. solution.py listeyi bu "
         "işlevle toplayıp toplam saniyeyi döndürmeli. Boş liste 0 eder.",
         {"duration.py": "def seconds(s):\n    return int(s.split(':')[0])\n",
          "solution.py": "from duration import seconds\n\ndef solve(rows):\n    return len(rows)\n"},
         [(["1:05"], 65), (["0:04", "2:00"], 124), ([], 0), (["120:00", "0:59"], 7259),
          (["00:30", "00:30", "00:30"], 90)]),
    case("basket", "multi",
         "money.py içinde [birim kuruş, adet] çarpımını hesapla. solution.py içinde tüm "
         "satırların toplamını tam sayı olarak döndür. İade adedi negatif olabilir.",
         {"money.py": "def subtotal(row):\n    return row[0] + row[1]\n",
          "solution.py": "from money import subtotal\n\ndef solve(rows):\n    return 0\n"},
         [([[10, 3]], 30), ([[2, 3], [7, 1]], 13), ([], 0), ([[20, -2], [1, 7]], -33),
          ([[999, 0], [5, 5]], 25)]),
    case("label-index", "multi",
         "labels.py İngilizce etiketi kırpıp küçük harfe çevirmeli. solution.py boşları atıp "
         "normalize edilmiş benzersiz etiketleri ilk görünme sırasıyla vermeli.",
         {"labels.py": "def clean(s):\n    return s\n",
          "solution.py": "from labels import clean\n\ndef solve(rows):\n    return sorted(rows)\n"},
         [([" A ", "a"], ["a"]), (["", "b", "a"], ["b", "a"]), ([], []),
          ([" ", " Cat ", "DOG", "cat", " dog "], ["cat", "dog"]), (["Z", "x"], ["z", "x"])]),
    tests("test-boundary", "fn, tam sayı yaşın en az 18 olup olmadığını döndürür.",
          [("n >= 18", True), ("n > 18", False), ("n >= 17", False),
           ("18 <= n", True), ("n == 18", False), ("n >= 0", False)]),
    tests("test-absolute", "fn, negatif, sıfır ve pozitif tam sayılarda mutlak değer hesaplar.",
          [("abs(n)", True), ("n", False), ("-n", False), ("max(n, -n)", True),
           ("abs(n) or 1", False), ("max(n, 0)", False)]),
    review("review-limit", "subject.py içinde 10 dahil olmak üzere daha büyük sayılar kabul edilmeli. "
           "reason için boundary, sign veya rounding seç.",
           "def accepted(count):\n    minimum = 10\n    return count > minimum\n",
           3, "boundary", (10, True, False)),
    review("review-round", "subject.py içinde her 4 girdide bir kutu gerekir. Kısmi kutular da sayılır. "
           "reason için boundary, sign veya rounding seç.",
           "def boxes(items):\n    return items // 4\n", 2, "rounding", (1, 1, 0)),
    case("clock", "feature", "Negatif olmayan tam saniyeyi HH:MM:SS metnine dönüştür. "
         "Saat en az iki basamaklı, 24'ten sonra sıfırlanmaz.",
         {"solution.py": "def solve(seconds):\n    return str(seconds)\n"},
         [(0, "00:00:00"), (3661, "01:01:01"), (59, "00:00:59"), (86400, "24:00:00"),
          (360002, "100:00:02")]),
    case("adjacent", "feature", "Art arda aynı görünen sayıları [sayı, tekrar] çiftlerine sıkıştır. "
         "Birbirinden ayrı grupları birleştirme.",
         {"solution.py": "def solve(values):\n    return values\n"},
         [([4, 4], [[4, 2]]), ([2, 3], [[2, 1], [3, 1]]), ([], []),
          ([0, 0, 2, 0], [[0, 2], [2, 1], [0, 1]]), ([-2, -2, -2], [[-2, 3]])]),
)


def build(output, max_case):
    if not 0 < max_case <= 1_000_000:
        raise ValueError("Specify a positive case ceiling up to 1 USD in micro-USD")
    output = output.resolve()
    if output.is_relative_to(Path(__file__).resolve().parents[1]):
        raise ValueError("Use a fresh directory outside the source checkout")
    output.mkdir(mode=0o700)
    rows, identities = [], {}
    for task in CASES:
        directory = output / task.key
        source = directory / "source"
        negative = directory / "negative"
        source.mkdir(parents=True)
        negative.mkdir()
        for name, text in task.files.items():
            (source / name).write_text(text, encoding="utf-8", newline="\n")
        control = {"main.py": 'print("null")\n'}
        (negative / "main.py").write_text(control["main.py"], encoding="utf-8", newline="\n")
        checks = [{"id": f"case-{i}", "input": arg, "expected": answer}
                  for i, (arg, answer) in enumerate(task.examples)]
        recipe = {
            "schema_version": "melissa.cli-recipe/v2",
            "agents": [{"profile": "melissa.code.implementer", "goal": task.goal, "write": True}],
            "writable_paths": list(task.writable),
            "protected_paths": sorted(set(task.files) - set(task.writable)),
            "max_cost_micro_usd": max_case, "wall_time_ms": 600_000,
            "language": "python", "entry": "main.py",
            "development_checks": checks[:2], "checks": checks[2:],
        }
        identities[task.key] = digest([task.category, task.files, control, recipe])
        write(directory / "recipe.private.json", {**recipe, "negative_workspace": str(negative)})
        rows.append({"id": task.key, "cohort": "repository" if task.category == "multi" else "small",
                     "goal": task.goal, "source": task.key + "/source", "negative": task.key + "/negative",
                     "recipe": task.key + "/recipe.private.json"})
    manifest = {"cases": rows, "case_hashes": identities, "suite_sha256": digest(identities),
                "categories": dict(Counter(task.category for task in CASES)),
                "max_case_micro_usd": max_case, "authorized_spend_micro_usd": 0,
                "provenance": "studio_pilot_v1_synthetic"}
    write(output / "cases.private.json", manifest)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--max-case-micro-usd", type=int, required=True)
    args = parser.parse_args()
    print(build(args.output, args.max_case_micro_usd)["suite_sha256"])
