//! The regulatory policy against 47 CFR Part 97, edge by edge (ADR-0018).

use super::*;

fn us() -> Policy {
    Policy::from_setting("us-fcc-part97")
}

/// The United States profile read the literal way (a ratio of powers), for the paths the
/// conservative reading closes — a profile that reads bandwidth so is one data change away.
fn us_power_reading() -> Policy {
    let mut profile = profile::load("us-fcc-part97").expect("loads");
    profile.bandwidth.reading = Reading::Power;
    Policy::Rules(Arc::new(profile))
}

fn station(
    dial: f64,
    control: ControlMode,
    license: LicenseClass,
    sideband: Sideband,
) -> Situation {
    Situation {
        dial_hz: Some(dial),
        dial_source: Some(DialSource::Radio),
        sideband: Some(sideband),
        control: Some(control),
        license: Some(license),
        itu_region: 2,
        margin_hz: 0.0,
        band_plan: false,
        power_w: None,
    }
}

fn local(dial: f64) -> Situation {
    station(dial, ControlMode::Local, LicenseClass::EXTRA, Sideband::Usb)
}

/// A data emission of known audio edges, the same under both readings: exact arithmetic.
fn data(low: f64, high: f64, direction: Direction) -> Transmission {
    Transmission {
        what: "a test emission".into(),
        kind: EmissionKind::Data,
        audio: Edges {
            power: [low, high],
            spectral: [low, high],
        },
        direction,
    }
}

/// Aether's own data frames at a rung of an air, as measured.
fn rung(bandwidth: usize, rung: usize, direction: Direction) -> Transmission {
    let air = occupancy::air(bandwidth).expect("measured");
    Transmission {
        what: format!("rung {rung} of the {bandwidth} Hz air"),
        kind: EmissionKind::Data,
        audio: air.rung(rung).expect("a rung"),
        direction,
    }
}

fn verdict(policy: &Policy, s: &Situation, tx: &Transmission) -> (Verdict, &'static str) {
    let d = policy.evaluate(s, tx);
    (d.verdict, d.code)
}

const LEGAL: (Verdict, &str) = (Verdict::Legal, "permitted");

// ── the RF range ─────────────────────────────────────────────────────

#[test]
fn the_rf_range_is_the_audio_on_the_dial_upper_or_mirrored_lower() {
    assert_eq!(
        rf_range(7_080_000.0, Sideband::Usb, 1000.0, 2000.0),
        (7_081_000.0, 7_082_000.0)
    );
    assert_eq!(
        rf_range(7_080_000.0, Sideband::Lsb, 1000.0, 2000.0),
        (7_078_000.0, 7_079_000.0)
    );
    // the dial is not the centre: a 2 300 Hz waveform centred at 1 500 Hz of audio
    let wide = occupancy::air(2300)
        .expect("measured")
        .rung(10)
        .expect("rung");
    let (lo, hi) = wide.range(Reading::Wider);
    let (rf_lo, rf_hi) = rf_range(7_080_000.0, Sideband::Usb, lo, hi);
    assert!((f64::midpoint(rf_lo, rf_hi) - 7_081_500.0).abs() < 10.0);
    assert!(rf_lo > 7_080_000.0, "all of it above the dial on USB");
}

// ── the edges of a data segment, to the hertz ────────────────────────

#[test]
fn a_data_segment_holds_a_signal_to_its_last_hertz_and_no_further() {
    let policy = us();
    let tx = data(1000.0, 2000.0, Direction::Originate);
    // 40 m data: 7.000–7.125 MHz; on USB the signal is dial + 1000 … dial + 2000
    let at = |dial: f64| verdict(&policy, &local(dial), &tx);
    assert_eq!(
        at(7_123_000.0),
        LEGAL,
        "the upper occupied edge exactly on the segment's"
    );
    assert_eq!(at(7_122_999.0), LEGAL, "one hertz inside");
    assert_eq!(
        at(7_123_001.0),
        (Verdict::Blocked, "outside_data_segment"),
        "one hertz beyond"
    );
    assert_eq!(
        at(6_999_000.0),
        LEGAL,
        "the lower occupied edge exactly on the segment's"
    );
    assert_eq!(at(6_999_001.0), LEGAL, "one hertz inside");
    assert_eq!(
        at(6_998_999.0).0,
        Verdict::Blocked,
        "one hertz below the band"
    );
    assert_eq!(
        at(6_900_000.0),
        (Verdict::Blocked, "out_of_band"),
        "well below"
    );
    // the 75 m phone band has no data at all
    assert_eq!(at(3_800_000.0), (Verdict::Blocked, "no_data_here"));
}

#[test]
fn on_the_lower_sideband_the_signal_is_mirrored_below_the_dial() {
    let policy = us();
    let tx = data(1000.0, 2000.0, Direction::Originate);
    let lsb = |dial: f64| {
        verdict(
            &policy,
            &station(dial, ControlMode::Local, LicenseClass::EXTRA, Sideband::Lsb),
            &tx,
        )
    };
    // dial − 2000 … dial − 1000
    assert_eq!(
        lsb(7_126_000.0),
        LEGAL,
        "the upper occupied edge exactly on the segment's"
    );
    assert_eq!(lsb(7_126_001.0).0, Verdict::Blocked, "one hertz beyond");
    assert_eq!(
        lsb(7_002_000.0),
        LEGAL,
        "the lower edge exactly on the band's"
    );
    assert_eq!(lsb(7_001_999.0).0, Verdict::Blocked);
}

#[test]
fn a_nominally_legal_dial_is_refused_when_the_signal_crosses_the_edge() {
    let policy = us();
    // the dial is inside the 40 m data segment; the 2 300 Hz waveform is not
    let tx = rung(2300, 10, Direction::Originate);
    let (_, audio_hi) = tx.audio.range(Reading::Wider);
    let beyond = 7_123_000.0 + audio_hi - 7_125_000.0;
    let d = policy.evaluate(&local(7_123_000.0), &tx);
    assert_eq!(d.verdict, Verdict::Blocked);
    assert_eq!(d.code, "outside_data_segment");
    assert!(beyond > 700.0, "{beyond}");
    assert!(
        d.summary
            .contains(&format!("extends {beyond:.0} Hz beyond")),
        "{}",
        d.summary
    );
    assert!(
        d.detail.contains("upper edge of the 40 m data segment"),
        "{}",
        d.detail
    );
    assert!(
        d.rf_high_hz
            .is_some_and(|hi| (hi - (7_125_000.0 + beyond)).abs() < 1e-6)
    );
    // the 500 Hz waveform fits there
    assert_eq!(
        verdict(
            &policy,
            &local(7_123_000.0),
            &rung(500, 10, Direction::Originate)
        ),
        LEGAL
    );
}

#[test]
fn the_margin_is_kept_at_the_edges() {
    let policy = us();
    let tx = data(1000.0, 2000.0, Direction::Originate);
    let mut s = local(7_123_000.0);
    s.margin_hz = 50.0;
    let d = policy.evaluate(&s, &tx);
    assert_eq!(d.code, "outside_data_segment");
    assert!(d.summary.contains("too close"), "{}", d.summary);
    s.dial_hz = Some(7_122_950.0);
    assert_eq!(verdict(&policy, &s, &tx), LEGAL);
}

// ── both waveforms, both operator controls ───────────────────────────

#[test]
fn an_operator_controls_the_station_locally_or_remotely_under_the_same_rules() {
    let policy = us();
    for control in [ControlMode::Local, ControlMode::Remote] {
        let s = station(14_080_000.0, control, LicenseClass::GENERAL, Sideband::Usb);
        for (bandwidth, top) in [(500, 14), (2300, 19)] {
            for r in [0, top] {
                for direction in [Direction::Originate, Direction::Respond] {
                    assert_eq!(
                        verdict(&policy, &s, &rung(bandwidth, r, direction)),
                        LEGAL,
                        "{bandwidth} {r} {control:?}"
                    );
                }
            }
        }
        // §97.221(c)'s 500 Hz is no condition on an operator's station
        let wide = policy.evaluate(&s, &rung(2300, 19, Direction::Originate));
        assert!(wide.bandwidth_hz > 2400.0 && wide.allowed());
    }
}

// ── automatic control ────────────────────────────────────────────────

fn automatic(dial: f64) -> Situation {
    station(
        dial,
        ControlMode::Automatic,
        LicenseClass::GENERAL,
        Sideband::Usb,
    )
}

#[test]
fn an_automatic_station_uses_either_waveform_inside_the_97_221_b_segments() {
    let policy = us();
    // 14.1005–14.112 MHz
    let s = automatic(14_103_000.0);
    for (bandwidth, r) in [(500, 5), (500, 14), (2300, 10), (2300, 19)] {
        for direction in [Direction::Originate, Direction::Respond] {
            let d = policy.evaluate(&s, &rung(bandwidth, r, direction));
            assert_eq!(
                (d.verdict, d.code),
                (Verdict::Legal, "automatic_segment"),
                "{bandwidth} {r}"
            );
            assert!(d.summary.contains("§97.221(b)"));
            assert_eq!(d.automatic_segment.map(|a| a.low_hz), Some(14_100_500.0));
        }
    }
    // a 2 300 Hz signal must fit the segment whole: 14.095–14.0995 is 4.5 kHz, and the
    // beacon gap above it is not in it
    let d = policy.evaluate(
        &automatic(14_097_500.0),
        &rung(2300, 10, Direction::Respond),
    );
    assert_eq!(d.code, "automatic_bandwidth", "{}", d.detail);
}

#[test]
fn outside_the_segments_an_automatic_station_may_only_answer_and_only_narrowly() {
    let policy = us();
    let s = automatic(14_080_000.0); // a data segment, not a §97.221(b) segment
    // a 400 Hz emission answering a station under local or remote control: §97.221(c)
    let narrow_answer = policy.evaluate(&s, &data(1300.0, 1700.0, Direction::Respond));
    assert_eq!(
        (narrow_answer.verdict, narrow_answer.code),
        (Verdict::Legal, "automatic_response")
    );
    // the same emission starting an exchange
    let narrow_call = policy.evaluate(&s, &data(1300.0, 1700.0, Direction::Originate));
    assert_eq!(narrow_call.code, "automatic_originate");
    assert!(
        narrow_call.summary.contains("may only respond"),
        "{}",
        narrow_call.summary
    );
    // the 2 300 Hz waveform either way
    for direction in [Direction::Respond, Direction::Originate] {
        let d = policy.evaluate(&s, &rung(2300, 10, direction));
        assert_eq!(d.code, "automatic_bandwidth");
        assert!(
            d.summary.contains("outside the §97.221(b)"),
            "{}",
            d.summary
        );
    }
    // an operator testing the station at the control point is not automatic control
    assert_eq!(
        verdict(&policy, &s, &rung(2300, 10, Direction::Operator)),
        LEGAL
    );
}

#[test]
fn the_500_hz_air_is_wider_than_500_hz_and_the_tone_floor_depends_on_the_reading() {
    // measured, not named: the narrow air's OFDM rungs exceed 500 Hz however the rule is
    // read, and the tone floor is under it as a ratio of powers but over it as a spectral
    // level — the conservative profile refuses both outside §97.221(b)
    let s = automatic(14_080_000.0);
    let conservative = us();
    let literal = us_power_reading();
    for policy in [&conservative, &literal] {
        assert_eq!(
            policy.evaluate(&s, &rung(500, 5, Direction::Respond)).code,
            "automatic_bandwidth"
        );
    }
    assert_eq!(
        conservative
            .evaluate(&s, &rung(500, 0, Direction::Respond))
            .code,
        "automatic_bandwidth"
    );
    assert_eq!(
        literal.evaluate(&s, &rung(500, 0, Direction::Respond)).code,
        "automatic_response"
    );
    assert_eq!(
        literal
            .evaluate(&s, &rung(500, 0, Direction::Originate))
            .code,
        "automatic_originate"
    );
}

#[test]
fn an_automatic_answer_never_climbs_past_500_hz() {
    // the ceiling the link's rate control is held to: however good the path
    let is_floor = |bandwidth: usize| move |r: usize| r < if bandwidth == 2300 { 6 } else { 4 };
    let s = automatic(14_080_000.0);
    let wide = occupancy::air(2300).expect("measured");
    let literal = us_power_reading();
    let ceiling = literal.ceiling(&s, wide, Direction::Respond, &is_floor(2300));
    // a session on the 2 300 Hz air's floor answers in its reply frame R1, 2 kHz wide
    // (ADR-0170), so even the floor's two rungs are over 500 Hz there: nothing
    assert_eq!(
        ceiling.rung, None,
        "the wide air's floor sessions answer in R1"
    );
    assert_eq!(
        ceiling.limit.as_ref().map(|d| d.code),
        Some("automatic_bandwidth")
    );
    // the conservative reading allows nothing there
    assert_eq!(
        us().ceiling(&s, wide, Direction::Respond, &is_floor(2300))
            .rung,
        None
    );
    // inside §97.221(b), everything
    let inside = us().ceiling(
        &automatic(14_103_000.0),
        wide,
        Direction::Respond,
        &is_floor(2300),
    );
    assert_eq!(inside.rung, Some(25));
    // an operator's station near a segment edge: the rungs that fit, and no more
    let edge = us().ceiling(
        &local(7_122_500.0),
        wide,
        Direction::Originate,
        &is_floor(2300),
    );
    // the fast tones up to 1.1 kHz fit, but a session's floor control frames are R1, 2 kHz
    // wide (ADR-0170), and they do not
    assert_eq!(edge.rung, None, "R1 does not fit");
    assert_eq!(edge.limit.map(|d| d.code), Some("outside_data_segment"));
}

// ── 60 m ─────────────────────────────────────────────────────────────

#[test]
fn sixty_metres_is_four_channels_and_a_segment() {
    let policy = us();
    let general =
        |dial: f64, sideband| station(dial, ControlMode::Local, LicenseClass::GENERAL, sideband);
    let wide = rung(2300, 10, Direction::Originate);
    // on the 5348 kHz channel: the dial on the carrier, 1.5 kHz below the centre
    let on = policy.evaluate(&general(5_346_500.0, Sideband::Usb), &wide);
    assert_eq!(
        (on.verdict, on.code),
        (Verdict::Legal, "sixty_channel"),
        "{}",
        on.detail
    );
    assert_eq!(
        policy
            .evaluate(&general(5_346_550.0, Sideband::Usb), &wide)
            .code,
        "sixty_channel"
    );
    assert_eq!(
        policy
            .evaluate(&general(5_346_550.0, Sideband::Usb), &wide)
            .verdict,
        Verdict::Blocked,
        "50 Hz off the carrier"
    );
    assert_eq!(
        policy
            .evaluate(&general(5_349_500.0, Sideband::Lsb), &wide)
            .verdict,
        Verdict::Blocked,
        "LSB"
    );
    // in the segment, anywhere it fits
    assert_eq!(
        policy
            .evaluate(&general(5_355_000.0, Sideband::Usb), &wide)
            .code,
        "sixty_segment"
    );
    assert_eq!(
        policy
            .evaluate(&general(5_365_000.0, Sideband::Usb), &wide)
            .verdict,
        Verdict::Blocked
    );
    // between channels
    assert_eq!(
        policy
            .evaluate(&general(5_380_000.0, Sideband::Usb), &wide)
            .code,
        "sixty_off_channel"
    );
    // CW on the centre; a tune tone nowhere on 60 m; no automatic control
    let id = Transmission {
        what: "the Morse identifier".into(),
        kind: EmissionKind::Cw,
        audio: Edges::tone(1500.0, occupancy::CW_HALF_WIDTH_HZ),
        direction: Direction::Originate,
    };
    assert!(
        policy
            .evaluate(&general(5_346_500.0, Sideband::Usb), &id)
            .allowed()
    );
    let tune = Transmission {
        kind: EmissionKind::Test,
        what: "the tune tone".into(),
        ..id.clone()
    };
    assert_eq!(
        policy
            .evaluate(&general(5_346_500.0, Sideband::Usb), &tune)
            .code,
        "sixty_emission"
    );
    let auto = station(
        5_346_500.0,
        ControlMode::Automatic,
        LicenseClass::GENERAL,
        Sideband::Usb,
    );
    assert_eq!(
        policy
            .evaluate(&auto, &rung(500, 0, Direction::Respond))
            .code,
        "automatic_excluded"
    );
    // a Technician has no 60 m
    let tech = station(
        5_346_500.0,
        ControlMode::Local,
        LicenseClass::TECHNICIAN,
        Sideband::Usb,
    );
    assert_eq!(policy.evaluate(&tech, &wide).code, "privilege");
}

// ── license classes ──────────────────────────────────────────────────

#[test]
fn a_license_class_reaches_only_its_privileges() {
    let policy = us();
    let class = |dial: f64, license| station(dial, ControlMode::Local, license, Sideband::Usb);
    let wide = rung(2300, 10, Direction::Originate);
    // 7.020 MHz is Extra only
    assert_eq!(
        verdict(&policy, &class(7_018_000.0, LicenseClass::EXTRA), &wide),
        LEGAL
    );
    assert_eq!(
        verdict(&policy, &class(7_018_000.0, LicenseClass::GENERAL), &wide),
        (Verdict::Blocked, "privilege")
    );
    assert_eq!(
        verdict(&policy, &class(7_080_000.0, LicenseClass::GENERAL), &wide),
        LEGAL
    );
    // a Technician's 40 m is CW only; their HF data is 28.0–28.3 MHz
    let tech = policy.evaluate(&class(7_080_000.0, LicenseClass::TECHNICIAN), &wide);
    assert_eq!(tech.code, "privilege");
    assert!(tech.summary.contains("only CW"), "{}", tech.summary);
    assert_eq!(
        verdict(
            &policy,
            &class(28_120_000.0, LicenseClass::TECHNICIAN),
            &wide
        ),
        LEGAL
    );
    // CW anywhere in the privileges
    let id = Transmission {
        what: "the Morse identifier".into(),
        kind: EmissionKind::Cw,
        audio: Edges::tone(1500.0, occupancy::CW_HALF_WIDTH_HZ),
        direction: Direction::Originate,
    };
    assert!(
        policy
            .evaluate(&class(7_080_000.0, LicenseClass::TECHNICIAN), &id)
            .allowed()
    );
    assert!(
        policy
            .evaluate(&class(14_300_000.0, LicenseClass::GENERAL), &id)
            .allowed(),
        "CW in the phone segment"
    );
    assert!(
        !policy
            .evaluate(&class(14_300_000.0, LicenseClass::GENERAL), &wide)
            .allowed(),
        "but no data there"
    );
}

// ── the voluntary band plan ──────────────────────────────────────────

#[test]
fn the_band_plan_advises_and_never_forbids() {
    let policy = us();
    let wide = rung(2300, 10, Direction::Originate);
    let mut s = local(14_078_000.0);
    s.band_plan = true;
    let inside = policy.evaluate(&s, &wide);
    assert_eq!(inside.verdict, Verdict::Legal);
    assert!(
        inside
            .guidance
            .as_deref()
            .is_some_and(|g| g.contains("band plan"))
    );
    s.dial_hz = Some(14_030_000.0); // legal, outside the customary data area
    let outside = policy.evaluate(&s, &wide);
    assert_eq!(outside.verdict, Verdict::Warning);
    assert!(outside.allowed());
    assert!(
        outside.summary.contains("legal under the FCC rules"),
        "{}",
        outside.summary
    );
    assert!(!outside.summary.contains("BLOCKED"));
    s.band_plan = false;
    assert_eq!(
        policy.evaluate(&s, &wide).verdict,
        Verdict::Legal,
        "guidance off"
    );
}

// ── nothing is guessed ───────────────────────────────────────────────

#[test]
fn what_cannot_be_known_is_a_refusal() {
    let policy = us();
    let wide = rung(2300, 10, Direction::Originate);
    let base = local(14_080_000.0);
    let without = |f: fn(&mut Situation)| {
        let mut s = base.clone();
        f(&mut s);
        policy.evaluate(&s, &wide).code
    };
    assert_eq!(without(|s| s.dial_hz = None), "no_dial");
    assert_eq!(without(|s| s.sideband = None), "no_sideband");
    assert_eq!(without(|s| s.control = None), "no_control");
    assert_eq!(without(|s| s.license = None), "no_license");
    assert_eq!(without(|s| s.itu_region = 3), "region");
    assert_eq!(Policy::Unset.evaluate(&base, &wide).code, "no_profile");
    let broken = Policy::from_setting("xx-nowhere");
    assert!(matches!(broken, Policy::Broken(_)));
    assert_eq!(broken.evaluate(&base, &wide).code, "profile_broken");
    // the operator's own word that no profile applies is not a guess
    assert!(
        Policy::from_setting("none")
            .evaluate(&base, &wide)
            .allowed()
    );
    // and only the policy makes leave to transmit
    assert!(policy.authorize(&base, &wide).is_ok());
    assert!(Policy::Unset.authorize(&base, &wide).is_err());
}

// ── safe dials ───────────────────────────────────────────────────────

#[test]
fn the_safe_dial_range_is_the_segment_less_the_signal() {
    let policy = us();
    let wide = occupancy::air(2300)
        .expect("measured")
        .rung(10)
        .expect("rung");
    let (lo, hi) = wide.range(Reading::Wider);
    let s = station(
        0.0,
        ControlMode::Local,
        LicenseClass::GENERAL,
        Sideband::Usb,
    );
    let dials = policy.safe_dials(&s, wide, Direction::Originate);
    let forty = dials.iter().find(|d| d.band == "40 m").expect("40 m");
    // General on 40 m data: 7.025–7.125 MHz
    assert!((forty.dial_low_hz - (7_025_000.0 - lo)).abs() < 1e-6);
    assert!((forty.dial_high_hz - (7_125_000.0 - hi)).abs() < 1e-6);
    // at either end the signal sits exactly on the segment's edges
    for dial in [forty.dial_low_hz, forty.dial_high_hz] {
        let mut here = s.clone();
        here.dial_hz = Some(dial);
        assert!(
            policy
                .evaluate(&here, &rung(2300, 10, Direction::Originate))
                .allowed()
        );
    }
    // the 60 m channels, each a single dial
    assert!(
        dials
            .iter()
            .any(|d| d.band == "60 m" && (d.dial_low_hz - 5_346_500.0).abs() < 1e-6)
    );
    // an automatic station: the §97.221(b) segments only
    let auto = station(
        0.0,
        ControlMode::Automatic,
        LicenseClass::GENERAL,
        Sideband::Usb,
    );
    let auto_dials = policy.safe_dials(&auto, wide, Direction::Respond);
    assert!(!auto_dials.is_empty(), "auto_dials is empty");
    assert!(
        auto_dials.iter().all(|d| d.rule == "§97.221(b)"),
        "{auto_dials:?}"
    );
    assert!(auto_dials.iter().all(|d| d.band != "60 m"));
}

// ── 6 m ──────────────────────────────────────────────────────────────

#[test]
fn six_metres_carries_data_above_50_1_mhz_for_technicians_and_up() {
    // §97.305(c)(4)(i)-(ii): RTTY and data on 50.1-54.0 MHz; §97.301(a): Technician,
    // General, Advanced and Amateur Extra hold 50-54 MHz, the Novice none of it
    let policy = us();
    let widest = rung(2300, 19, Direction::Originate);
    for class in [
        LicenseClass::TECHNICIAN,
        LicenseClass::GENERAL,
        LicenseClass::ADVANCED,
        LicenseClass::EXTRA,
    ] {
        let s = station(50_690_000.0, ControlMode::Local, class, Sideband::Usb);
        let d = policy.evaluate(&s, &widest);
        assert_eq!((d.verdict, d.code), LEGAL, "{class:?}: {}", d.detail);
        assert!(d.summary.contains("6 m"), "{}", d.summary);
    }
    let novice = station(
        50_690_000.0,
        ControlMode::Local,
        LicenseClass::NOVICE,
        Sideband::Usb,
    );
    assert_eq!(policy.evaluate(&novice, &widest).verdict, Verdict::Blocked);
    // 50.0-50.1 MHz is CW only: a data signal must be all of it above 50.1 MHz
    let below = policy.evaluate(&local(50_050_000.0), &widest);
    assert_eq!(below.verdict, Verdict::Blocked, "{}", below.detail);
    let straddling = policy.evaluate(&local(50_098_500.0), &widest);
    assert_eq!(
        straddling.verdict,
        Verdict::Blocked,
        "{}",
        straddling.detail
    );
    assert_eq!(verdict(&policy, &local(50_100_000.0), &widest), LEGAL);
    // and all of it below 54 MHz
    let top = policy.evaluate(&local(53_998_500.0), &widest);
    assert_eq!(top.verdict, Verdict::Blocked, "{}", top.detail);
    assert_eq!(verdict(&policy, &local(53_997_000.0), &widest), LEGAL);
}

#[test]
fn an_automatic_station_may_send_data_anywhere_data_goes_on_six_metres() {
    // §97.221(b): "on the 6 m or shorter wavelength bands" — the whole of the data segment,
    // either waveform, calling as well as answering
    let policy = us();
    for dial in [50_690_000.0, 52_100_000.0, 53_500_000.0] {
        for (bandwidth, r) in [(500, 14), (2300, 19)] {
            let d = policy.evaluate(&automatic(dial), &rung(bandwidth, r, Direction::Originate));
            assert_eq!(
                (d.verdict, d.code),
                (Verdict::Legal, "automatic_segment"),
                "{dial} {bandwidth}: {}",
                d.detail
            );
        }
    }
}

#[test]
fn six_metres_judges_bandwidth_by_its_own_rule() {
    // §97.307(f)(5) authorizes 20 kHz on 6 m and (f)(2) a communications-quality SSB
    // channel's width: the narrower decides, and the refusal cites 6 m's rule, not HF's
    let policy = us();
    let too_wide = data(200.0, 3300.0, Direction::Originate);
    let d = policy.evaluate(&local(50_690_000.0), &too_wide);
    assert_eq!(d.code, "too_wide", "{}", d.detail);
    assert_eq!(d.rule, "§97.307(f)(2), (5)");
    let d = policy.evaluate(&local(14_100_000.0), &too_wide);
    assert_eq!(d.code, "too_wide", "{}", d.detail);
    assert_eq!(d.rule, "§97.307(f)(3)");
}

#[test]
fn the_six_metre_band_plan_puts_data_in_its_non_voice_area() {
    let policy = us();
    let widest = rung(2300, 19, Direction::Originate);
    let mut s = local(50_690_000.0);
    s.band_plan = true;
    let inside = policy.evaluate(&s, &widest);
    assert_eq!(inside.verdict, Verdict::Legal, "{}", inside.summary);
    // legal elsewhere in the band, and said to be outside the plan's data area
    s.dial_hz = Some(50_900_000.0);
    let control_channels = policy.evaluate(&s, &widest);
    assert!(control_channels.allowed());
    assert_eq!(control_channels.verdict, Verdict::Warning);
    // the safe dials include 6 m's
    let dials = policy.safe_dials(
        &local(50_690_000.0),
        occupancy::air(2300)
            .expect("measured")
            .rung(19)
            .expect("a rung"),
        Direction::Originate,
    );
    assert!(dials.iter().any(|d| d.band == "6 m"), "{dials:?}");
}

// ── the dial list's proposals ────────────────────────────────────────

#[test]
fn every_proposed_dial_carries_its_air_where_its_name_says() {
    // A gateway dial carries every transmission of its air under automatic control; a P2P
    // dial carries them under local control, inside the band plan's data area, and off 6 m
    // is refused under automatic control (it is outside every §97.221(b) segment). A General
    // operator, the default 50 Hz margin, the band plan consulted.
    let policy = us();
    for proposal in crate::memories::defaults() {
        let name = &proposal.name;
        let dial = proposal.hz as f64;
        let bandwidth = if name.contains("at 500 Hz") {
            500
        } else {
            2300
        };
        let air = occupancy::air(bandwidth).expect("measured");
        let mut sent: Vec<Edges> = air.rungs.iter().map(|r| r.edges).collect();
        sent.push(air.control(true));
        sent.push(air.control(false));
        let gateway = name.contains(" gateway") && name.ends_with(", automatic control (proposed)");
        assert!(
            gateway || (name.contains(" P2P") && name.ends_with(", attended (proposed)")),
            "{name}"
        );
        let (control, direction) = if gateway {
            (ControlMode::Automatic, Direction::Respond)
        } else {
            (ControlMode::Local, Direction::Originate)
        };
        let s = Situation {
            margin_hz: 50.0,
            band_plan: true,
            ..station(dial, control, LicenseClass::GENERAL, Sideband::Usb)
        };
        for edges in &sent {
            let tx = Transmission {
                what: format!("the {bandwidth} Hz air"),
                kind: EmissionKind::Data,
                audio: *edges,
                direction,
            };
            let d = policy.evaluate(&s, &tx);
            assert_eq!(d.verdict, Verdict::Legal, "{name}: {} {}", d.code, d.detail);
        }
        if !gateway && dial < 50e6 {
            let s = Situation {
                control: Some(ControlMode::Automatic),
                ..s
            };
            let widest = Transmission {
                what: "the widest rung".into(),
                kind: EmissionKind::Data,
                audio: air.rungs.last().expect("a rung").edges,
                direction: Direction::Respond,
            };
            assert_eq!(
                policy.evaluate(&s, &widest).verdict,
                Verdict::Blocked,
                "{name}"
            );
        }
    }
}

// ── rules files for any country, and safe mode (ADR-0167) ────────────

/// The United States file with automatic control allowed as `allowed` says.
fn us_automatic(allowed: profile::AutomaticAllowed) -> Policy {
    let mut profile = profile::load("us-fcc-part97").expect("loads");
    profile.automatic.allowed = allowed;
    Policy::Rules(Arc::new(profile))
}

#[test]
fn safe_mode_lets_an_attended_station_send_and_says_who_checks() {
    let d = Policy::from_setting("safe").evaluate(
        &local(7_101_000.0),
        &data(1000.0, 2000.0, Direction::Originate),
    );
    assert_eq!((d.verdict, d.code), (Verdict::Legal, "safe_mode"));
    assert!(d.detail.contains("control operator"), "{}", d.detail);
}

#[test]
fn safe_mode_refuses_a_station_under_automatic_control() {
    let safe = Policy::from_setting("safe");
    for direction in [Direction::Originate, Direction::Respond] {
        let d = safe.evaluate(&automatic(7_101_000.0), &data(1000.0, 2000.0, direction));
        assert_eq!(
            (d.verdict, d.code),
            (Verdict::Blocked, "safe_mode"),
            "{direction:?}"
        );
    }
    // the operator's own test at an automatic station is the operator's
    let d = safe.evaluate(
        &automatic(7_101_000.0),
        &data(1000.0, 2000.0, Direction::Operator),
    );
    assert_eq!(d.code, "safe_mode");
    assert!(d.allowed());
}

#[test]
fn none_still_lets_an_automatic_station_send() {
    // `none` is the host-keyed station's and the operator's own word: unchanged (ADR-0167 §2.7)
    let d = Policy::from_setting("none").evaluate(
        &automatic(7_101_000.0),
        &data(1000.0, 2000.0, Direction::Originate),
    );
    assert_eq!(d.code, "no_rules");
    assert!(d.allowed());
}

#[test]
fn a_class_the_file_does_not_know_transmits_nothing() {
    let mut profile = profile::load("us-fcc-part97").expect("loads");
    let novice = profile
        .privileges
        .by_class
        .remove("novice")
        .expect("a class");
    profile
        .privileges
        .by_class
        .insert("full".to_owned(), novice);
    profile.classes.retain(|c| c.id != "novice");
    let policy = Policy::Rules(Arc::new(profile));
    let s = station(
        7_101_000.0,
        ControlMode::Local,
        LicenseClass::NOVICE,
        Sideband::Usb,
    );
    let (v, code) = verdict(&policy, &s, &data(1000.0, 2000.0, Direction::Originate));
    assert_eq!((v, code), (Verdict::Blocked, "unknown_class"));
}

#[test]
fn a_file_with_no_automatic_control_refuses_it_everywhere() {
    let policy = us_automatic(profile::AutomaticAllowed::None);
    // inside a §97.221(b) segment, where the US file allows it
    let (v, code) = verdict(
        &policy,
        &automatic(14_105_000.0),
        &data(1000.0, 2000.0, Direction::Respond),
    );
    assert_eq!((v, code), (Verdict::Blocked, "automatic_not_allowed"));
    // and local control is still judged as before
    assert_eq!(
        verdict(
            &policy,
            &local(14_075_000.0),
            &data(1000.0, 2000.0, Direction::Originate)
        ),
        LEGAL
    );
}

#[test]
fn a_file_with_automatic_control_wherever_data_is_allows_it_outside_the_us_segments() {
    let segments = us_automatic(profile::AutomaticAllowed::Segments);
    let data_anywhere = us_automatic(profile::AutomaticAllowed::Data);
    // 14.075 MHz: inside the 20 m data segment, outside §97.221(b)'s 14.0950–14.0995 / 14.1005–14.112
    let s = automatic(14_075_000.0);
    let tx = data(1000.0, 2000.0, Direction::Originate);
    assert!(!segments.evaluate(&s, &tx).allowed());
    let d = data_anywhere.evaluate(&s, &tx);
    assert_eq!((d.verdict, d.code), (Verdict::Legal, "automatic_data"));
    // outside the data segment it is still refused
    assert!(
        !data_anywhere
            .evaluate(&automatic(14_200_000.0), &tx)
            .allowed()
    );
}

#[test]
fn the_decisions_name_the_files_authority() {
    let mut profile = profile::load("us-fcc-part97").expect("loads");
    "Ofwhat".clone_into(&mut profile.authority_short);
    let policy = Policy::Rules(Arc::new(profile));
    let d = policy.evaluate(
        &local(14_075_000.0),
        &data(1000.0, 2000.0, Direction::Originate),
    );
    assert!(
        d.summary.starts_with("Ofwhat: data permitted"),
        "{}",
        d.summary
    );
    assert!(!d.summary.contains("FCC"), "{}", d.summary);
}

#[test]
fn the_us_file_is_checked_by_kk4oda() {
    let us = profile::load("us-fcc-part97").expect("loads");
    assert_eq!(us.format, 2);
    assert_eq!(us.check.status, profile::CheckStatus::Checked);
    assert!(us.check().is_ok());
    assert_eq!(us.check.sentence(), "Checked by KK4ODA on 2026-12-25.");
}

#[test]
fn a_file_that_says_it_is_checked_must_name_who_checked_it() {
    let mut us = profile::load("us-fcc-part97").expect("loads");
    us.check.checked_by = None;
    assert!(us.check().is_err());
    us.check.checked_by = Some(profile::Checker {
        name: "A Checker".to_owned(),
        callsign: Some("N0CALL".to_owned()),
        society: None,
        on: "2026-12-25".to_owned(),
        scope: "every range".to_owned(),
    });
    assert!(us.check().is_ok());
    assert_eq!(
        us.check.sentence(),
        "Checked by A Checker N0CALL on 2026-12-25."
    );
    us.check.status = profile::CheckStatus::Draft;
    assert!(us.check().is_err(), "a draft names nobody who checked it");
}

#[test]
fn every_class_has_privileges_and_every_privilege_list_a_class() {
    let mut us = profile::load("us-fcc-part97").expect("loads");
    us.classes.pop();
    assert!(us.check().is_err());
}

#[test]
fn the_view_shows_a_class_its_data_and_automatic_segments() {
    let us = profile::load("us-fcc-part97").expect("loads");
    let v = view::view(&us, Some("general"));
    assert_eq!(v["class"], "general");
    assert_eq!(v["checked"], true);
    let twenty = v["bands"]
        .as_array()
        .expect("bands")
        .iter()
        .find(|b| b["band"] == "20 m")
        .expect("20 m");
    assert_ne!(
        twenty["data"].as_array().expect("data").len(),
        0,
        "{twenty}"
    );
    assert_ne!(
        twenty["automatic"].as_array().expect("automatic").len(),
        0,
        "{twenty}"
    );
    // a Novice has no 20 m privileges, so no 20 m line
    let v = view::view(&us, Some("novice"));
    assert!(
        v["bands"]
            .as_array()
            .expect("bands")
            .iter()
            .all(|b| b["band"] != "20 m")
    );
    // a class the file does not know shows its most privileged
    assert_eq!(view::view(&us, Some("full"))["class"], "extra");
    assert_eq!(v["third_party"]["rule"], "§97.115");
}

#[test]
fn any_class_a_known_file_names_parses() {
    for id in [
        "extra",
        "advanced",
        "general",
        "technician",
        "novice",
        "full",
        "intermediate",
        "foundation",
    ] {
        assert_eq!(LicenseClass::parse(id).map(LicenseClass::name), Some(id));
    }
    assert_eq!(LicenseClass::parse("amateur"), None);
}

// ── the United Kingdom's draft ───────────────────────────────────────

fn uk() -> Policy {
    Policy::Rules(Arc::new(profile::load("uk-ofcom-ofw611").expect("loads")))
}

fn uk_station(dial: f64, control: ControlMode, class: &str) -> Situation {
    let mut s = station(
        dial,
        control,
        LicenseClass::parse(class).expect("a UK class"),
        Sideband::Usb,
    );
    s.itu_region = 1;
    s
}

#[test]
fn the_uk_file_loads_and_is_a_draft() {
    let p = profile::load("uk-ofcom-ofw611").expect("loads");
    assert_eq!(p.itu_region, 1);
    assert_eq!(p.check.status, profile::CheckStatus::Draft);
    assert!(p.check.checked_by.is_none());
    assert_eq!(p.authority_short, "Ofcom");
    assert!(p.data.max_bandwidth_hz.is_none(), "no limit outside 5 MHz");
}

#[test]
fn a_uk_foundation_station_sends_data_on_20_m_attended_and_unattended() {
    let policy = uk();
    let tx = data(1000.0, 2000.0, Direction::Originate);
    assert_eq!(
        verdict(
            &policy,
            &uk_station(14_100_000.0, ControlMode::Local, "foundation"),
            &tx
        ),
        LEGAL
    );
    let d = policy.evaluate(
        &uk_station(14_100_000.0, ControlMode::Automatic, "foundation"),
        &data(1000.0, 2000.0, Direction::Respond),
    );
    assert!(d.allowed(), "{} {}", d.code, d.summary);
}

#[test]
fn only_a_uk_full_licence_has_60_m_and_only_inside_its_ranges() {
    let policy = uk();
    let tx = data(1000.0, 2000.0, Direction::Originate);
    // 5354–5358 kHz: dial 5354.0 kHz, signal 5355.0–5356.0 kHz
    assert_eq!(
        verdict(
            &policy,
            &uk_station(5_354_000.0, ControlMode::Local, "full"),
            &tx
        ),
        LEGAL
    );
    let (v, code) = verdict(
        &policy,
        &uk_station(5_354_000.0, ControlMode::Local, "foundation"),
        &tx,
    );
    assert_eq!((v, code), (Verdict::Blocked, "privilege"));
    // 5358–5362 kHz is a gap between two ranges
    let gap = policy.evaluate(&uk_station(5_357_500.0, ControlMode::Local, "full"), &tx);
    assert!(!gap.allowed(), "{} {}", gap.code, gap.summary);
}

#[test]
fn a_uk_station_under_automatic_control_stays_off_60_m() {
    let (v, code) = verdict(
        &uk(),
        &uk_station(5_354_000.0, ControlMode::Automatic, "full"),
        &data(1000.0, 2000.0, Direction::Respond),
    );
    assert_eq!((v, code), (Verdict::Blocked, "automatic_excluded"));
}

#[test]
fn a_uk_file_refuses_a_station_set_to_region_2() {
    let mut s = uk_station(14_100_000.0, ControlMode::Local, "full");
    s.itu_region = 2;
    let (v, code) = verdict(&uk(), &s, &data(1000.0, 2000.0, Direction::Originate));
    assert_eq!((v, code), (Verdict::Blocked, "region"));
}

#[test]
fn a_us_station_sends_data_on_2_m_and_70_cm_above_430_mhz() {
    let policy = Policy::Rules(Arc::new(profile::load("us-fcc-part97").expect("loads")));
    let tx = data(1000.0, 2000.0, Direction::Originate);
    let tech = |dial, control| station(dial, control, LicenseClass::TECHNICIAN, Sideband::Usb);
    assert!(
        policy
            .evaluate(&tech(145_010_000.0, ControlMode::Automatic), &tx)
            .allowed()
    );
    assert!(
        policy
            .evaluate(&tech(441_000_000.0, ControlMode::Local), &tx)
            .allowed()
    );
    // 420–430 MHz: barred north of Line A, and Aether cannot tell where the station is
    assert!(
        !policy
            .evaluate(&tech(425_000_000.0, ControlMode::Local), &tx)
            .allowed()
    );
}
