"""Bar chart of the VARA vs Aether comparison (RESULTS.md numbers)."""

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

speed = [  # point, vara, aether, target
    ("WGN +20", 31718, 37372, 44000),
    ("WGN +25", 36243, 45472, 44000),
    ("WGN +30", 35736, 47707, 44000),
    ("MPG +20", 19424, 26572, 23650),
    ("MPG +25", 21798, 33758, 31350),
    ("MPG +30", 23712, 39797, 41250),
    ("MPP +20", 14261, 25231, 24200),
    ("MPP +25", 15886, 30960, 26400),
    ("MPP +30", 15538, 34823, 37400),
]
weak = [("MPG 0", 1328, 1573, 1500), ("MPP 0", 1458, 1489, 1500)]

VARA, AETHER, TARGET = "#9aa3ad", "#2a6fdb", "#c0392b"


def panel(ax, rows, title, ylabel):
    x = np.arange(len(rows))
    w = 0.38
    v = [r[1] for r in rows]
    a = [r[2] for r in rows]
    ax.bar(x - w / 2, v, w, color=VARA, label="VARA HF 4.9.0")
    ax.bar(x + w / 2, a, w, color=AETHER, label="Aether 0.3.0-beta.26")
    for i, r in enumerate(rows):
        ax.hlines(
            r[3], i - 0.45, i + 0.45, color=TARGET, lw=2, label="ARSFI target" if i == 0 else None
        )
        ratio = r[2] / r[1]
        ax.text(
            i + w / 2,
            max(r[2], r[3]) * 1.005,
            f"{ratio:.2f}×" if ratio < 1.1 else f"{ratio:.1f}×",
            ha="center",
            va="bottom",
            fontsize=8,
        )
    ax.set_xticks(x, [r[0] for r in rows])
    ax.set_title(title, loc="left", fontsize=11)
    ax.set_ylabel(ylabel)
    ax.spines[["top", "right"]].set_visible(False)
    ax.yaxis.set_major_formatter(
        matplotlib.ticker.FuncFormatter(lambda y, _: f"{y:,.0f}".replace(",", " "))
    )


fig, (a1, a2) = plt.subplots(1, 2, figsize=(13, 5.2), gridspec_kw={"width_ratios": [4.2, 1]})
panel(a1, speed, "Speed points: 120 000 B, S:N in dB", "Goodput, B/min")
panel(a2, weak, "Weak points: 32 000 B, 0 dB", "Goodput, B/min")
a1.legend(frameon=False, loc="upper right", fontsize=9)
fig.suptitle(
    "VARA HF vs Aether on ARSFI's channels: five trials a point, 110 of 110 delivered "
    "(labels: Aether ÷ VARA)",
    x=0.01,
    ha="left",
    fontsize=12,
)
fig.tight_layout()
fig.savefig("docs/images/arsfi-vara-comparison.png", dpi=160)
