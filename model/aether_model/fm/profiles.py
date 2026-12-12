"""The recorded radios as channel models: Gate 2's fitted profiles (ADR-0115 §3,
``docs/research/aether-fm/04-gate2-fit.md``; the fits are ``scratch/gate2/fit-A7..D7.json``).

Each is one direction between the home station and the Stone Mountain station: the sender's
sound card and radio, the path, the receiver's radio and sound card. The numbers are the fits'
own, rounded; the path's CNR is the bench's to set.

``cards=False`` takes out the stations' sound-card noise (the fits' ``send_noise`` and
``rx_noise``): Gate 2 found the recordings' 12–14 dB ceiling to be the mountain station's
audio path, not the radios, so the bench reads every radio both as recorded and without it.
"""

from __future__ import annotations

from dataclasses import replace

from aether_model.fm.channel import (
    Compressor,
    FmLinkConfig,
    PathConfig,
    ReceiverConfig,
    SoundCardConfig,
    SquelchConfig,
    TransmitterConfig,
    flat_port,
    narrow_voice,
    wide_voice,
)

_FITS: dict[str, dict[str, float | bool]] = {
    # A7: the mountain's FTM-6000 to the home TM-D710
    "ftm6000-d710": {
        "squelch": False,
        "tx_gain": 15.02,
        "tx_p": 1.911,
        "tx_hp": 447.7,
        "tx_hpo": 2,
        "tx_lp": 20000.0,
        "tx_lpo": 2,
        "send_noise": -29.16,
        "rx_gain": -10.81,
        "rx_hp": 332.3,
        "rx_hpo": 4,
        "rx_lp": 2538.9,
        "rx_lpo": 2,
        "rx_noise": -45.97,
    },
    # B7: the home TM-D710 to the mountain's FTM-6000
    "d710-ftm6000": {
        "squelch": True,
        "tx_gain": 23.19,
        "tx_p": 1.928,
        "tx_hp": 270.0,
        "tx_hpo": 2,
        "tx_lp": 3600.2,
        "tx_lpo": 4,
        "rx_gain": -18.38,
        "rx_hp": 340.0,
        "rx_hpo": 4,
        "rx_lp": 2840.8,
        "rx_lpo": 5,
        "rx_noise": -32.52,
    },
    # C7: the mountain's FTM-6000 to the home IC-9700 (FM-D, USB audio)
    "ftm6000-ic9700": {
        "squelch": False,
        "tx_gain": 13.11,
        "tx_p": 1.911,
        "tx_hp": 447.7,
        "tx_hpo": 2,
        "tx_lp": 20000.0,
        "tx_lpo": 2,
        "send_noise": -33.02,
        "rx_gain": -16.59,
        "rx_hp": 323.1,
        "rx_hpo": 3,
        "rx_lp": 2643.7,
        "rx_lpo": 5,
        "rx_tone": 1245.3,
        "rx_noise": -38.44,
    },
    # D7: the home IC-9700 to the mountain's FTM-6000
    "ic9700-ftm6000": {
        "squelch": True,
        "tx_gain": 26.17,
        "tx_p": 2.292,
        "tx_hp": 250.0,
        "tx_hpo": 3,
        "tx_lp": 3130.0,
        "tx_lpo": 24,
        "comp_thr": -5.742,
        "comp_ratio": 10.0,
        "rx_gain": -18.38,
        "rx_hp": 340.0,
        "rx_hpo": 4,
        "rx_lp": 2840.8,
        "rx_lpo": 5,
        "rx_noise": -32.52,
    },
}

RADIOS: tuple[str, ...] = tuple(_FITS)
"""The recorded directions, sender first."""


def radio(name: str, cnr: float, seed: int = 0, cards: bool = True) -> FmLinkConfig:
    """One recorded direction at the given CNR."""
    p = _FITS[name]
    comp = None
    if "comp_thr" in p:
        comp = Compressor(threshold=10 ** (float(p["comp_thr"]) / 20), ratio=float(p["comp_ratio"]))
    tx = TransmitterConfig(
        gain_db=float(p["tx_gain"]),
        limiter_smoothness=float(p["tx_p"]),
        highpass_hz=float(p["tx_hp"]),
        highpass_order=int(p["tx_hpo"]),
        splatter_hz=float(p["tx_lp"]),
        splatter_order=int(p["tx_lpo"]),
        compressor=comp,
    )
    rx = ReceiverConfig(
        gain_db=float(p["rx_gain"]),
        highpass_hz=float(p["rx_hp"]),
        highpass_order=int(p["rx_hpo"]),
        lowpass_hz=float(p["rx_lp"]),
        lowpass_order=int(p["rx_lpo"]),
        tone_hz=float(p["rx_tone"]) if "rx_tone" in p else None,
        squelch=SquelchConfig() if p["squelch"] else None,
    )
    send = p.get("send_noise") if cards else None
    heard = p.get("rx_noise") if cards else None
    return FmLinkConfig(
        sender_card=SoundCardConfig(noise_dbfs=None if send is None else float(send)),
        transmitter=tx,
        path=PathConfig(cnr_db=cnr),
        receiver=rx,
        receiver_card=SoundCardConfig(noise_dbfs=None if heard is None else float(heard)),
        seed=seed,
    )


PRESETS = {"wide": wide_voice, "narrow": narrow_voice, "flat": flat_port}
"""ADR-0115's uncalibrated profiles: a 25 kHz and a 12.5 kHz voice path, and the flat port."""


def link(name: str, cnr: float, seed: int = 0) -> FmLinkConfig:
    """A profile or a recorded radio by name: ``wide``, ``narrow``, ``flat``, a name from
    :data:`RADIOS`, or one of those with ``/radio`` (no station card noise)."""
    if name in PRESETS:
        return PRESETS[name](cnr, seed)
    base, _, rest = name.partition("/")
    return radio(base, cnr, seed, cards=rest != "radio")


def with_path(config: FmLinkConfig, path: PathConfig) -> FmLinkConfig:
    """The same link over another path (fading, Doppler), its CNR kept."""
    return replace(config, path=replace(path, cnr_db=config.path.cnr_db))
