"""Compare matched ECLIPSE sessions, including the direction of all three pairs."""
from pathlib import Path
from statistics import median
import json

labels = {"nursery-4096": "SpiderMonkey 4 МиБ", "nursery-32768": "SpiderMonkey 32 МиБ",
          "mozjemalloc-f": "mozjemalloc f"}
cases = (("home", "data", "Домашняя"), ("example", "data", "Example"),
         ("google", "data", "Google"), ("google", "idle", "Google 60 с"))
report = ["# ECLIPSE · Сравнение по парам", "",
          "Каждая строка сравнивает три пары запусков на одной машине. "
          "Изменение — медиана разностей «опыт минус контроль». "
          "Отрицательное значение означает снижение. МБ десятичные. "
          "Победа в паре требует снижения одновременно Private WS и Private Bytes. "
          "Время измерено до появления заголовка окна. Оно не равно времени полной загрузки.",
          ""]
identity = set()


def compare(data, phase):
    pairs = {}
    for r in data["records"]:
        index = (r["round"], r["mode"])
        if index in pairs:
            raise ValueError("Repeated sample")
        if r["verified"]:
            pairs[index] = r
    if set(pairs) != {(i, m) for i in (1, 2, 3) for m in ("control", "eco")}:
        return None
    diffs = []
    for i in (1, 2, 3):
        base, trial = (pairs[i, m] for m in ("control", "eco"))
        if not (base["responding"] and trial["responding"]):
            return None
        a, b = base[phase], trial[phase]
        def faults(s):
            elapsed = s["samples"][-1]["ms"] - s["samples"][0]["ms"]
            return 1000 * s["pageFaults"] / elapsed
        diffs.append([(b[k] - a[k]) / 1e6 for k in ("privateWS", "privateBytes", "peakPrivateWS")]
                     + [trial["titleMs"] - base["titleMs"], b["cpuOneCorePercent"] - a["cpuOneCorePercent"],
                        faults(b) - faults(a)])
    return sum(d[0] < 0 and d[1] < 0 for d in diffs), [median(col) for col in zip(*diffs)]


for trial, title in reversed(labels.items()):
    report.extend([f"## {title}", "",
                   "| Сценарий | Победы | Δ WS, МБ | Δ Private Bytes, МБ | Δ пик WS, МБ | Δ заголовок, мс | Δ CPU, п.п. ядра | Δ ошибок страниц/с |",
                   "|---|---:|---:|---:|---:|---:|---:|---:|"])
    for page, phase, name in cases:
        path = Path("series") / trial / "results" / f"{page}.json"
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        if data["control"] != trial or data["page"] != page:
            raise ValueError(f"Inconsistent series {trial}/{page}")
        identity.add((data["launcher"], data["xul"]))
        result = compare(data, phase)
        if result is None:
            unavailable = sum(1 for row in data["records"] if row.get("responding") is False)
            line = f"| {name} | Недостаточно пар, без отклика {unavailable} | — | — | — | — | — | — |"
        else:
            wins, deltas = result
            fields = [f"{x:+.2f}" for x in deltas]
            if phase == "idle":
                fields[3] = "—"
            line = f"| {name} | {wins}/3 | " + " | ".join(fields) + " |"
        report.append(line)
    print(f"::notice::{trial} " + " ".join(report[-4:]))
    report.append("")
if len(identity) != 1:
    raise ValueError("Different browser binaries")
report.append("Три пары дают предварительную оценку. Для выбора обычного профиля нужна "
              "повторная проверка на реальном ПК, включая воспроизведение и переключение вкладок.")
Path("comparison.md").write_text("\n".join(report) + "\n", encoding="utf-8")
