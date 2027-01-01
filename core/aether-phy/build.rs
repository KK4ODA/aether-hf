//! Compile the air-interface constants into the crate.
//!
//! The Schmidl–Cox and chip sequences, the tone floor's sync patterns and frame kinds are
//! exported from the reference model by `tools/make_phy_tables.py`. They are fixed constants
//! that two stations must agree on exactly, so they are data, not something to be regenerated
//! by reimplementing the model's random number generator. One [`Tables`] per waveform: the
//! wide 2 300 Hz one and the narrow 500 Hz one, which have different carrier maps, different
//! chip sets, different acquisition thresholds and different OFDM modes on their ladders but
//! the same shape; and one `TONE` block for the tone floor (ADR-0013), the same on both, with
//! the fast kinds of ADR-0014 that only the wide ladder carries and the four-tone middle kinds
//! of ADR-0015 that only the narrow one does.

use std::{env, fmt::Write as _, fs, path::PathBuf};

/// Hex-packed sign bits (1 meaning −1) back into `+1.0 / -1.0`.
fn unpack_signs(hex: &str, len: usize) -> Vec<f64> {
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("bad hex"))
        .collect();
    (0..len)
        .map(|i| {
            if (bytes[i / 8] >> (7 - i % 8)) & 1 == 1 {
                -1.0
            } else {
                1.0
            }
        })
        .collect()
}

fn literal(values: &[f64]) -> String {
    let mut out = String::new();
    for value in values {
        let _ = write!(out, "{value:?}, ");
    }
    out
}

fn usizes(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|v| v.as_u64().expect("an unsigned").to_string())
        .collect()
}

/// The dense layout's chips (ADR-0164), one pilot symbol long each, laid out as the ordinary
/// ones are; how many modes they name and how long each is.
fn dense_chips(
    out: &mut String,
    prefix: &str,
    doc: &serde_json::Value,
    n_rv: usize,
) -> (usize, usize) {
    let dense = doc["dense_chips"].as_array().expect("dense_chips");
    let dense_modes = doc["dense_modes"].as_u64().expect("dense_modes") as usize;
    let dense_len = doc["chips_per_symbol"].as_u64().expect("chips_per_symbol") as usize;
    assert_eq!(dense.len(), n_rv * dense_modes, "a sequence a mode and RV");
    let _ = writeln!(
        out,
        "static {prefix}_DENSE_CHIPS: [f64; {}] = [",
        dense.len() * dense_len
    );
    for hex in dense {
        let hex = hex.as_str().expect("dense chip sequence");
        let _ = writeln!(out, "    {}", literal(&unpack_signs(hex, dense_len)));
    }
    out.push_str("];\n");
    (dense_modes, dense_len)
}

/// The grid twins' chips (ADR-0170), two pilot symbols long each, by `rv * twins + twin`; how
/// many twins they name and how long each is. None on an air without twins.
fn grid_chips(
    out: &mut String,
    prefix: &str,
    doc: &serde_json::Value,
    n_rv: usize,
) -> (usize, usize) {
    let grid = doc["grid_chips"].as_array().expect("grid_chips");
    let twins = doc["grid_twins"].as_array().expect("grid_twins").len();
    let len = 2 * doc["chips_per_symbol"].as_u64().expect("chips_per_symbol") as usize;
    assert_eq!(grid.len(), n_rv * twins, "a grid sequence a twin and RV");
    let _ = writeln!(
        out,
        "static {prefix}_GRID_CHIPS: [f64; {}] = [",
        grid.len() * len
    );
    for hex in grid {
        let hex = hex.as_str().expect("grid chip sequence");
        let _ = writeln!(out, "    {}", literal(&unpack_signs(hex, len)));
    }
    out.push_str("];\n");
    (twins, len)
}

/// One waveform's block of the JSON as Rust statics under `prefix`, plus its `Tables`.
fn waveform(out: &mut String, prefix: &str, doc: &serde_json::Value, n_rv: usize) {
    let sc_len = doc["sc_length"].as_u64().expect("sc_length") as usize;
    let chip_len = doc["chip_length"].as_u64().expect("chip_length") as usize;
    let n_modes = doc["n_modes"].as_u64().expect("n_modes") as usize;
    let bandwidth = doc["bandwidth_hz"].as_u64().expect("bandwidth_hz") as usize;
    let control_mode_index = doc["control_mode_index"].as_u64().unwrap_or(0) as usize;

    let even = usizes(&doc["even_carriers"]);
    let _ = writeln!(
        out,
        "static {prefix}_EVEN_CARRIERS: [usize; {}] = [{}];",
        even.len(),
        even.join(", ")
    );
    let ladder = usizes(&doc["ofdm_ladder"]);
    let _ = writeln!(
        out,
        "static {prefix}_OFDM_LADDER: [usize; {}] = [{}];",
        ladder.len(),
        ladder.join(", ")
    );
    let tone_data: Vec<String> = doc["tone_data"]
        .as_array()
        .expect("tone_data")
        .iter()
        .map(|v| format!("{:?}", v.as_str().expect("a kind's name")))
        .collect();
    let _ = writeln!(
        out,
        "static {prefix}_TONE_DATA: [&str; {}] = [{}];",
        tone_data.len(),
        tone_data.join(", ")
    );
    for (name, key) in [("SC_DATA", "DATA"), ("SC_CONTROL", "CONTROL")] {
        let hex = doc["schmidl_cox"][key].as_str().expect("sc sequence");
        let _ = writeln!(
            out,
            "static {prefix}_{name}: [f64; {sc_len}] = [{}];",
            literal(&unpack_signs(hex, sc_len))
        );
    }
    // chips flat, row-major: sequence `i` is `[i * chip_length .. (i + 1) * chip_length]`
    let _ = writeln!(
        out,
        "static {prefix}_MODE_CHIPS: [f64; {}] = [",
        n_rv * n_modes * chip_len
    );
    for rv in 0..n_rv {
        for mode in 0..n_modes {
            let hex = doc["mode_chips"][format!("{rv}_{mode}")]
                .as_str()
                .expect("chip sequence");
            let _ = writeln!(out, "    {}", literal(&unpack_signs(hex, chip_len)));
        }
    }
    out.push_str("];\n");
    let (dense_modes, dense_len) = dense_chips(out, prefix, doc, n_rv);
    let (grid_twins, grid_len) = grid_chips(out, prefix, doc, n_rv);
    let pilots = doc["pilot_sequence"].as_array().expect("pilot_sequence");
    let _ = writeln!(
        out,
        "static {prefix}_PILOT_SEQUENCE: [(f64, f64); {}] = [",
        pilots.len()
    );
    for point in pilots {
        let (re, im) = (
            point[0].as_f64().expect("re"),
            point[1].as_f64().expect("im"),
        );
        let _ = writeln!(out, "    ({re:?}, {im:?}),");
    }
    out.push_str("];\n");
    let _ = writeln!(
        out,
        "pub(crate) static {prefix}: Tables = Tables {{\n    bandwidth_hz: {bandwidth},\n    \
         sc_length: {sc_len},\n    chip_length: {chip_len},\n    n_modes: {n_modes},\n    \
         chip_correlation_bound: {:?},\n    acquisition_threshold: {:?},\n    \
         even_carriers: &{prefix}_EVEN_CARRIERS,\n    sc_data: &{prefix}_SC_DATA,\n    \
         sc_control: &{prefix}_SC_CONTROL,\n    mode_chips: &{prefix}_MODE_CHIPS,\n    \
         dense_modes: {dense_modes},\n    dense_length: {dense_len},\n    \
         dense_chips: &{prefix}_DENSE_CHIPS,\n    \
         grid_twins: {grid_twins},\n    grid_length: {grid_len},\n    \
         grid_chips: &{prefix}_GRID_CHIPS,\n    \
         pilot_sequence: &{prefix}_PILOT_SEQUENCE,\n    \
         control_mode_index: {control_mode_index},\n    \
         ofdm_ladder: &{prefix}_OFDM_LADDER,\n    \
         tone_data: &{prefix}_TONE_DATA,\n}};",
        doc["chip_correlation_bound"]
            .as_f64()
            .expect("chip_correlation_bound"),
        doc["acquisition_threshold"]
            .as_f64()
            .expect("acquisition_threshold"),
    );
}

/// A tone-floor kind as a `ToneKind` literal.
fn tone_kind(doc: &serde_json::Value) -> String {
    format!(
        "ToneKind {{ name: {:?}, payload_bytes: {}, data_symbols: {}, patterns: &[{}], \
         control: {}, data_symbol_samples: {}, data_ramp_samples: {}, data_tones: {} }}",
        doc["name"].as_str().expect("name"),
        doc["payload_bytes"].as_u64().expect("payload_bytes"),
        doc["data_symbols"].as_u64().expect("data_symbols"),
        usizes(&doc["patterns"]).join(", "),
        doc["control"].as_bool().expect("control"),
        doc["data_symbol_samples"]
            .as_u64()
            .expect("data_symbol_samples"),
        doc["data_ramp_samples"]
            .as_u64()
            .expect("data_ramp_samples"),
        doc["data_tones"].as_u64().expect("data_tones"),
    )
}

/// A list of kinds as a static array named `name`.
fn tone_kinds(out: &mut String, name: &str, list: &serde_json::Value) {
    let kinds: Vec<String> = list
        .as_array()
        .expect("tone kinds")
        .iter()
        .map(tone_kind)
        .collect();
    let _ = writeln!(
        out,
        "static {name}: [ToneKind; {}] = [\n    {},\n];",
        kinds.len(),
        kinds.join(",\n    ")
    );
}

/// The tone floor's block (ADR-0013).
fn tone(out: &mut String, doc: &serde_json::Value) {
    let f = |key: &str| doc[key].as_f64().unwrap_or_else(|| panic!("tone {key}"));
    let u = |key: &str| doc[key].as_u64().unwrap_or_else(|| panic!("tone {key}"));
    let det = &doc["detector"];
    let df = |key: &str| {
        det[key]
            .as_f64()
            .unwrap_or_else(|| panic!("detector {key}"))
    };
    let du = |key: &str| {
        det[key]
            .as_u64()
            .unwrap_or_else(|| panic!("detector {key}"))
    };
    let patterns = doc["sync_patterns"].as_array().expect("sync_patterns");
    let sync = u("sync_symbols");
    let _ = writeln!(
        out,
        "static TONE_SYNC_PATTERNS: [[usize; {sync}]; {}] = [",
        patterns.len()
    );
    for p in patterns {
        let _ = writeln!(out, "    [{}],", usizes(p).join(", "));
    }
    out.push_str("];\n");
    tone_kinds(out, "TONE_DATA_KINDS", &doc["data"]);
    tone_kinds(out, "TONE_FAST_KINDS", &doc["fast"]);
    tone_kinds(out, "TONE_NARROW_KINDS", &doc["narrow"]);
    let _ = writeln!(
        out,
        "pub(crate) static TONE: ToneTables = ToneTables {{\n    fs: {:?},\n    \
         symbol_samples: {},\n    tones: {},\n    ramp_samples: {},\n    edge_samples: {},\n    \
         gain_db: {:?},\n    sync_symbols: {sync},\n    sync_patterns: &TONE_SYNC_PATTERNS,\n    \
         control: {},\n    reply: {},\n    data: &TONE_DATA_KINDS,\n    fast: &TONE_FAST_KINDS,\n    \
         narrow: &TONE_NARROW_KINDS,\n    \
         hop_div: {},\n    bin_div: {},\n    \
         clip: {:?},\n    max_cfo_hz: {:?},\n    threshold: {:?},\n    min_hits: {},\n    \
         min_block_hits: {},\n    min_first_hits: {},\n    contradiction: {:?},\n    \
         contradiction_share: {:?},\n    faded_block_hits: {},\n    max_contradictions: {},\n    clean_block_hits: {},\n    count_hits: {},\n    \
         count_margin: {},\n    announce_threshold: {:?},\n    \
         lookahead: {},\n    \
         announce_lookahead: {},\n}};",
        f("fs"),
        u("symbol_samples"),
        u("tones"),
        u("ramp_samples"),
        u("edge_samples"),
        f("gain_db"),
        tone_kind(&doc["control"]),
        tone_kind(&doc["reply"]),
        du("hop_div"),
        du("bin_div"),
        df("clip"),
        df("max_cfo_hz"),
        df("threshold"),
        du("min_hits"),
        du("min_block_hits"),
        du("min_first_hits"),
        df("contradiction"),
        df("contradiction_share"),
        du("faded_block_hits"),
        du("max_contradictions"),
        du("clean_block_hits"),
        du("count_hits"),
        du("count_margin"),
        df("announce_threshold"),
        du("lookahead"),
        du("announce_lookahead"),
    );
}

/// The tables the reference model exported.
fn tables() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/preamble_tables.json");
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=build.rs");

    let text = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} ({e}); run tools/make_phy_tables.py",
            path.display()
        )
    });
    serde_json::from_str(&text).expect("preamble table is not JSON")
}

fn main() {
    let doc = tables();
    let n_rv = doc["n_rv"].as_u64().expect("n_rv") as usize;

    let mut out = String::new();
    out.push_str("// @generated by build.rs from data/preamble_tables.json - do not edit.\n\n");
    let _ = writeln!(out, "pub(crate) const N_RV: usize = {n_rv};");
    out.push_str(
        "/// One waveform's air-interface constants.\n\
         #[derive(Debug)]\n\
         pub(crate) struct Tables {\n    \
             pub bandwidth_hz: usize,\n    \
             pub sc_length: usize,\n    \
             pub chip_length: usize,\n    \
             pub n_modes: usize,\n    \
             pub chip_correlation_bound: f64,\n    \
             pub acquisition_threshold: f64,\n    \
             pub even_carriers: &'static [usize],\n    \
             pub sc_data: &'static [f64],\n    \
             pub sc_control: &'static [f64],\n    \
             /// Row-major: sequence `i` is `[i * chip_length .. (i + 1) * chip_length]`.\n    \
             pub mode_chips: &'static [f64],\n    \
             /// Modes of the dense layout (ADR-0164), after the ordinary ones.\n    \
             pub dense_modes: usize,\n    \
             pub dense_length: usize,\n    \
             /// Row-major, as `mode_chips`: `dense_length` chips each.\n    \
             pub dense_chips: &'static [f64],\n    \
             /// Grid twins (ADR-0170), after the dense modes: their chip sequences' count,\n    \
             /// length (two pilot symbols' data carriers) and chips, by `rv * twins + twin`.\n    \
             pub grid_twins: usize,\n    \
             pub grid_length: usize,\n    \
             pub grid_chips: &'static [f64],\n    \
             pub pilot_sequence: &'static [(f64, f64)],\n    \
             pub control_mode_index: usize,\n    \
             /// The OFDM modes on the ladder, ascending, above the tone floor's rungs.\n    \
             pub ofdm_ladder: &'static [usize],\n    \
             /// The tone kinds on the ladder, by name, below the OFDM modes (ADR-0014).\n    \
             pub tone_data: &'static [&'static str],\n\
         }\n\n\
         /// One kind of tone-floor frame (ADR-0013): what it carries, how long it is, and the\n\
         /// sync patterns that name it, one per redundancy version.\n\
         #[derive(Debug, PartialEq, Eq)]\n\
         pub struct ToneKind {\n    \
             /// Its name, as the model and the reports give it.\n    \
             pub name: &'static str,\n    \
             /// Payload bytes a frame carries.\n    \
             pub payload_bytes: usize,\n    \
             /// Symbols of coded data.\n    \
             pub data_symbols: usize,\n    \
             /// Indices into the sync patterns, by redundancy version.\n    \
             pub patterns: &'static [usize],\n    \
             /// Whether it is the control frame.\n    \
             pub control: bool,\n    \
             /// Samples in a data symbol: a sync symbol's for the floor's own kinds, a half or\n    \
             /// a quarter of one for the fast kinds (ADR-0014) and the narrow middle ones\n    \
             /// (ADR-0015).\n    \
             pub data_symbol_samples: usize,\n    \
             /// The data's glide between tones, in samples.\n    \
             pub data_ramp_samples: usize,\n    \
             /// Tones the data symbols are drawn from: the floor's sixteen, or the narrow middle\n    \
             /// kinds' four (ADR-0015).\n    \
             pub data_tones: usize,\n\
         }\n\n\
         /// The tone floor's constants (ADR-0013).\n\
         #[derive(Debug)]\n\
         pub(crate) struct ToneTables {\n    \
             pub fs: f64,\n    \
             pub symbol_samples: usize,\n    \
             pub tones: usize,\n    \
             pub ramp_samples: usize,\n    \
             pub edge_samples: usize,\n    \
             pub gain_db: f64,\n    \
             pub sync_symbols: usize,\n    \
             pub sync_patterns: &'static [[usize; 8]],\n    \
             pub control: ToneKind,\n    \
             /// The reply frame R1 (ADR-0170): the 2 300 Hz air's floor control frame in a\n    \
             /// fast session.\n    \
             pub reply: ToneKind,\n    \
             pub data: &'static [ToneKind],\n    \
             pub fast: &'static [ToneKind],\n    \
             pub narrow: &'static [ToneKind],\n    \
             pub hop_div: usize,\n    \
             pub bin_div: usize,\n    \
             pub clip: f64,\n    \
             pub max_cfo_hz: f64,\n    \
             pub threshold: f64,\n    \
             pub min_hits: usize,\n    \
             pub min_block_hits: usize,\n    \
             pub min_first_hits: usize,\n    \
             pub contradiction: f64,\n    \
             pub contradiction_share: f64,\n    \
             pub faded_block_hits: usize,\n    \
             pub max_contradictions: usize,\n    \
             pub clean_block_hits: usize,\n    \
             pub count_hits: usize,\n    \
             pub count_margin: usize,\n    \
             pub announce_threshold: f64,\n    \
             pub lookahead: usize,\n    \
             pub announce_lookahead: usize,\n\
         }\n\n",
    );
    let waveforms = doc["waveforms"].as_object().expect("waveforms");
    let mut names = Vec::new();
    for (name, block) in waveforms {
        waveform(&mut out, name, block, n_rv);
        names.push(name.clone());
    }
    tone(&mut out, &doc["tone"]);
    let _ = writeln!(
        out,
        "/// The tables of the waveform with this nominal bandwidth, if it has any.\n\
         pub(crate) fn for_bandwidth(hz: usize) -> Option<&'static Tables> {{\n    \
             [{}].into_iter().find(|t| t.bandwidth_hz == hz)\n\
         }}",
        names
            .iter()
            .map(|n| format!("&{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let dest = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("preamble_tables.rs");
    fs::write(&dest, out).expect("cannot write generated preamble tables");
}
