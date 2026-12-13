"""Render offline, script-free ECLIPSE diagnostics from the paired Windows runs."""
import json
from collections import Counter
from pathlib import Path
from statistics import median

out = ["""<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>VANTA · ECLIPSE</title><style>
body{font:16px/1.55 system-ui;background:#070e1b;color:#f0f6ff;margin:5vw auto;width:min(1000px,92%)}
header{color:#80b3ff;letter-spacing:4px}h1{font-size:clamp(25px,5vw,46px);line-height:1.16}
section{background:#101c31;padding:2% 4%;margin:24px 0;border-radius:22px;overflow:auto}
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums;white-space:nowrap}
td,th{padding:9px;text-align:right;border-bottom:1px solid #263752}
td:first-child,th:first-child{text-align:left}th,p,summary{color:#b6cae8}
summary{cursor:pointer;padding:16px 0}.up{color:#ffad96}.down{color:#73e5d0}
small{color:#a2b5d0}</style><header>VANTA &nbsp; / &nbsp; ECLIPSE</header>
<h1>Что изменилось после отключения служб новой вкладки</h1>
<p>Windows CI · Медианы трёх запусков на профиль · МБ = 1 000 000 байт.
Контроль использует прежнее оформление ECLIPSE и те же настройки за исключением lean.js.
Учтено дерево процессов от лаунчера. Снижение отмечено бирюзовым, рост — оранжевым.</p>"""]
roles = {"browser":"Окно Gecko", "launcher":"Лаунчер", "gpu":"Графика",
         "socket":"Сеть", "rdd":"Декодирование", "utility":"Служебные",
         "tab":"Контент", "content":"Контент", "gmplugin":"Медиаплагины",
         "vr":"VR", "forkserver":"Fork server", "unknown":"Без классификации"}
modes = ("control", "eco")
identity = set()


def table(rows):
    out.append("<table><tr><th>Показатель</th><th>Контроль</th><th>Новый</th><th>Разница</th></tr>")
    for label, (before, after) in rows:
        delta = after - before
        color = "up" if delta > 0 else "down" if delta < 0 else ""
        out.append(f'<tr><td>{label}</td><td>{before:,.2f}</td><td>{after:,.2f}</td>'
                   f'<td class="{color}">{delta:+,.2f}</td></tr>')
    out.append("</table>")


def render(data, key, title):
    out.append(f"<section><h2>{title}</h2>")
    runs = [[r for r in data["records"] if r["mode"] == mode and r["verified"]] for mode in modes]
    if any(sorted(r["round"] for r in group) != [1, 2, 3] for group in runs):
        out.append("<p>Недостаточно подтверждённых пар. Сравнение пропущено.</p></section>")
        return
    metrics = [("Private WS · МБ", "privateWS", 1e6), ("Private Bytes · МБ", "privateBytes", 1e6),
               ("Пик Private WS · МБ", "peakPrivateWS", 1e6), ("CPU · % ядра", "cpuOneCorePercent", 1),
               ("Страничные ошибки", "pageFaults", 1), ("Макс. процессов", "maxProcesses", 1)]
    rows = [(label, [median(r[key][field] for r in group)/scale for group in runs])
            for label, field, scale in metrics]
    if key == "data":
        rows.append(("До заголовка · мс", [median(r["titleMs"] for r in group) for group in runs]))
    table(rows)
    totals = []
    for group in runs:
        values = []
        for run in group:
            sample = run[key]
            by_role = Counter()
            for process in sample["lastProcesses"]:
                by_role[roles[process["role"]]] += process["privateWS"]
            if sum(by_role.values()) != sample["samples"][-1]["privateWS"]:
                raise ValueError("Inconsistent process total")
            values.append(by_role)
        totals.append(values)
    out.append("<details><summary>Private WS по ролям в конце интервала · МБ</summary>")
    labels = sorted({label for group in totals for row in group for label in row})
    table([(label, [median(row[label] for row in group)/1e6 for group in totals]) for label in labels])
    out.append("<p>Медианы по ролям не обязаны складываться в общую медиану. "
               "Завершившиеся процессы могут попасть в группу без классификации.</p></details></section>")
    print(f"::notice::{title} WS {rows[0][1][0]:.2f} to {rows[0][1][1]:.2f} MB")


for page, title in [("home", "Домашняя"), ("google", "Поиск Google"), ("example", "Example Domain")]:
    data = json.loads(Path(f"results/{page}.json").read_text(encoding="utf-8-sig"))
    if data["page"] != page or data["control"] != "ECLIPSE before lean.js":
        raise ValueError("Wrong benchmark")
    identity.add((data["xul"], data["launcher"]))
    render(data, "data", title)
    if page == "google":
        render(data, "idle", "Поиск Google через минуту")
if len(identity) != 1:
    raise ValueError("Different builds")
out.append("<small>Первый интервал начинается через 7 секунд после обнаружения заголовка. "
           "Страничные ошибки включают мягкие. Принудительная очистка памяти не применяется.</small></html>")
Path("ECLIPSE.html").write_text("\n".join(out), encoding="utf-8")
