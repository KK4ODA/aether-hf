# SPDX-License-Identifier: MIT OR Apache-2.0
"""What a sender put on the cable, kept small enough to write with every trial
(``docs/spec/modem-benchmark.md`` §2.3 to §2.5).

The channel hands each block of the sender's audio to ``TxStats.feed`` before it fades it. A
block over ``ACTIVE`` (-60 dBFS mean square) counts as the sender being on; a run of active
blocks is one transmission, and a transmission ends after ``GAP_BLOCKS`` quiet blocks. For each
transmission the stats keep its mean square and a histogram of its instantaneous envelope power,
in 0.1 dB bins; the whole trial's histogram is their sum. The envelope is the analytic signal's
(the audio and its Hilbert transform), halved, so that its mean is the audio's mean square: it is
the RF envelope an SSB transmitter makes from the audio, so a steady tone reads 0 dB over its
mean, as its PEP does, where the audio's own samples would read 3 dB. From those, ``summary``
gives the mean power over every transmitted sample (the receiver view's signal), each
transmission's 99.9 % peak (the same-radio view's), and the CCDF of envelope power over mean
power (§2.5). It also gives the mean in 300-3300 Hz over the same samples, which is what a
point's noise is set from (§2.3): S:N is measured in that band, and a modem that puts some of
its power outside it would otherwise run every point under its nominal S:N.
"""

from __future__ import annotations

import numpy as np
from scipy.signal import butter, sosfilt, sosfilt_zi

AUDIO_RATE = 48_000
BAND_HZ = (300.0, 3300.0)
"""A2's band, where S:N is measured; the channel's own filter (``tools/channel_server.py``)."""
BAND = butter(8, list(BAND_HZ), btype="bandpass", fs=AUDIO_RATE, output="sos")

ACTIVE = 1e-6
GAP_BLOCKS = 5
LOW_DB = -90.0
HIGH_DB = 10.0
STEP_DB = 0.1
BINS = round((HIGH_DB - LOW_DB) / STEP_DB)


def envelope_power(prev: np.ndarray, cur: np.ndarray) -> np.ndarray:
    """|analytic signal|^2 / 2 of ``cur``, computed over ``prev`` + ``cur`` so the block's edge
    is not the transform's."""
    x = np.concatenate([prev, cur]).astype(np.float64)
    n = len(x)
    h = np.zeros(n)
    h[0] = 1.0
    if n % 2 == 0:
        h[n // 2] = 1.0
        h[1 : n // 2] = 2.0
    else:
        h[1 : (n + 1) // 2] = 2.0
    a = np.fft.ifft(np.fft.fft(x) * h)
    return (np.abs(a[len(prev) :]) ** 2) / 2.0


def _hist(p: np.ndarray) -> np.ndarray:
    db = 10.0 * np.log10(np.maximum(p, 1e-30))
    idx = np.clip(((db - LOW_DB) / STEP_DB).astype(np.int64), 0, BINS - 1)
    return np.bincount(idx, minlength=BINS)


def _quantile_db(hist: np.ndarray, q: float) -> float:
    """The instantaneous power, dBFS, that a share ``q`` of the samples lie at or below
    (the upper edge of the bin it falls in)."""
    c = np.cumsum(hist)
    i = int(np.searchsorted(c, q * c[-1]))
    return LOW_DB + (i + 1) * STEP_DB


class TxStats:
    def __init__(self) -> None:
        self.total = np.zeros(BINS, dtype=np.int64)
        self.sumsq = 0.0
        self.n = 0
        self.txs: list[dict] = []
        self._cur: dict | None = None
        self._quiet = 0
        self.blocks = 0
        self._prev = np.zeros(0)
        self._zi = sosfilt_zi(BAND) * 0.0
        self.band_sumsq = 0.0

    def feed(self, audio: np.ndarray) -> None:
        self.blocks += 1
        prev, self._prev = self._prev, np.asarray(audio, dtype=np.float64)
        if len(prev) != len(audio):
            prev = np.zeros(len(audio))
        ms = float(np.mean(np.square(audio)))
        band, self._zi = sosfilt(BAND, self._prev, zi=self._zi)
        if ms > ACTIVE:
            if self._cur is None:
                self._cur = {
                    "start_block": self.blocks - 1,
                    "sumsq": 0.0,
                    "n": 0,
                    "hist": np.zeros(BINS, dtype=np.int64),
                }
            self._quiet = 0
            h = _hist(envelope_power(prev, self._prev))
            self._cur["hist"] += h
            self._cur["sumsq"] += float(np.dot(audio, audio))
            self._cur["n"] += len(audio)
            self.total += h
            self.sumsq += float(np.dot(audio, audio))
            self.band_sumsq += float(np.dot(band, band))
            self.n += len(audio)
        elif self._cur is not None:
            self._quiet += 1
            if self._quiet >= GAP_BLOCKS:
                self._close()

    def _close(self) -> None:
        cur, self._cur = self._cur, None
        if cur is None or cur["n"] == 0:
            return
        mean = 10 * np.log10(cur["sumsq"] / cur["n"])
        self.txs.append(
            {
                "start_block": cur["start_block"],
                "samples": cur["n"],
                "mean_dbfs": round(float(mean), 2),
                "peak999_dbfs": round(_quantile_db(cur["hist"], 0.999), 2),
                "peak9999_dbfs": round(_quantile_db(cur["hist"], 0.9999), 2),
            }
        )

    def summary(self) -> dict:
        self._close()
        if not self.n:
            return {
                "tx_mean_dbfs": None,
                "tx_band_mean_dbfs": None,
                "transmissions": [],
                "ccdf": [],
            }
        mean = 10 * np.log10(self.sumsq / self.n)
        # CCDF: the share of samples whose power exceeds the mean by x dB, x = 0..14 by 0.5
        c = np.cumsum(self.total[::-1])[::-1] / self.n
        ccdf = []
        for x in np.arange(0.0, 14.01, 0.5):
            i = int(np.clip(((mean + x) - LOW_DB) / STEP_DB, 0, BINS - 1))
            ccdf.append([round(float(x), 1), float(c[i])])
        return {
            "tx_mean_dbfs": round(float(mean), 2),
            "tx_band_mean_dbfs": round(
                float(10 * np.log10(max(self.band_sumsq, 1e-30) / self.n)), 2
            ),
            "tx_samples": self.n,
            "papr999_db": round(_quantile_db(self.total, 0.999) - float(mean), 2),
            "papr9999_db": round(_quantile_db(self.total, 0.9999) - float(mean), 2),
            "transmissions": self.txs,
            "ccdf": ccdf,
        }
