"""Junta as linhas BENCH de várias séries: python3 compare.py *.txt (medianas entre séries)."""
import statistics as st
import sys

rows, order = {}, []
for path in sys.argv[1:]:
    for line in open(path, encoding="utf-8"):
        if line.startswith("BENCH|") and line.count("|") == 3:
            _, net, variant, numbers = line.strip().split("|")
            if net not in order:
                order.append(net)
            rows.setdefault((net, variant), []).append([float(n) for n in numbers.split()])
print("medianas entre séries; tempos em ms: mediana / p95 / máximo")
for net in order:
    print(f"\n{net}")
    print(f"  {'':15} n  img/s Mbit/s qualid. | {'atraso da imagem':>19} | {'idade à vista':>19} | {'rato':>16} | {'tecla solta':>16} | {'som':>16} perdido | partidas, quedas, em UDP")
    for (name, variant), runs in rows.items():
        if name != net:
            continue
        m = [st.median(column) for column in zip(*runs)]
        t = lambda at, w: f"{m[at]:.0f} / {m[at + 1]:.0f} / {m[at + 2]:.0f}".rjust(w)
        print(f"  {variant:15} {len(runs)}  {m[0]:5.1f} {m[1]:6.1f} {m[2]:7.1f} | {t(3, 19)} | {t(6, 19)} | {t(9, 16)} | {t(13, 16)} | {t(17, 16)} {max(m[20], 0):5.1f} % | {m[21]:.0f}, {m[22]:.0f}, {m[23]:.0f} %")
