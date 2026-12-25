# ADR-0167: Rules files for every country, drafts marked unchecked, and safe mode where none exists

**Status:** proposed 2026-12-25 (the author's three choices of 2026-12-25, below); step 2 built
2026-12-25, with safe mode as a value of its own (§2.7a).

## 1. Context

Aether knows one administration's rules: `data/regulatory/us-fcc-part97.json` (ADR-0018), read
from the e-CFR. Its only other choice is "none", under which Aether checks nothing but the
identifier's callsign (`NO_PROFILE_DETAIL`), automatic control included. RadioPost holds its own
US-only tables in code: the callsigns a gateway may hand third-party mail to
(`radiopost::thirdparty::own_prefixes`, `arrangements`) and the segments where a gateway may run
unattended (`radiopost::forwarding::segments`). A RadioPost gateway in any other country hands
Internet mail to nobody and may publish no window. An operator outside the United States meets
either no help or no check at all, and has to work the rules out alone. The author's reason for
this work (2026-12-24): a single new operator abroad finds the rules daunting.

The profile format also carries US assumptions in its types:

* `Privileges` has five fixed fields (`extra`, `advanced`, `general`, `technician`, `novice`) and
  `LicenseClass` is the same five;
* `Automatic` is §97.221's shape: segments, conditions elsewhere, excluded bands;
* the decisions' texts name the FCC and Part 97 sections in code (`"FCC: CW permitted anywhere in
  your privileges"`, `NO_PROFILE_DETAIL`'s §97.119(a));
* nothing in a file says who read it, or whether anyone in that country checked the reading.

The author's choices (2026-12-25, asked one at a time):

1. A file written from the regulator's own text ships at once, marked *not yet checked by a local
   ham*. It is marked checked only once a named local ham or national society has checked it.
2. An unchecked file allows everything it says (automatic control and third-party mail
   included), with a warning on screen that no local ham has checked it.
3. The United Kingdom (Ofcom) is the first country after the United States.

## 2. Decision

### 2.1 One file per administration, one format, read by both programs

A rules file is JSON, one per administration, named `<iso>-<authority>-<rules>.json` with the
ISO 3166-1 alpha-2 code (`us-fcc-part97`, `gb-ofcom-licence`). `country` is that ISO code (`GB`,
never `UK`). Every number in it is read from the regulator's own text, cited by its clause in a
`rule` field beside it; none is written from memory or from a secondary source. A voluntary band
plan stays in `band_plan`, marked as guidance.

Aether's `core/aetherd/data/regulatory/` holds the files. RadioPost carries byte-identical copies
and reads the part it needs (§2.6); its CI compares its copies with Aether's `master`.

The format gains a version, `"format": 2`. A file without it is format 1 (the US file today) and
reads as before.

### 2.2 Who read it, and who checked it

Every file has a `check` block:

```json
"check": {
  "status": "draft",
  "written_from": "Ofcom, Amateur Radio Wireless Telegraphy Licence Conditions Booklet (OFW611), 21 February 2024",
  "written_on": "2026-12-26",
  "checked_by": null
}
```

`status` is `draft` or `checked`. `checked_by` is null for a draft, and for a checked file names
the person or society, the callsign where there is one, the date and what was checked:
`{"name": "...", "callsign": "...", "society": "...", "on": "2027-01-10", "scope": "every range,
class and limit against the licence"}`. Only a commit that adds a real check sets `checked`; a
test refuses `checked` with no `checked_by` and `draft` with one. Nobody is named as a checker
without having checked, and nobody is contacted to check a file without the author's word.

A draft allows everything it says (the author's choice 2). The panel shows the status wherever
the rules show: Setup step 1, the header's rules badge and its reasoning panel, and the
Diagnostics tab's Rules card say *Draft: written from <source>, not yet checked by a local ham*,
and a draft's decisions end with the same sentence in their detail.

### 2.3 Licence classes come from the file

`classes` lists the licence classes, most privileged first: `[{"id": "full", "name": "Full"},
...]`. `privileges` becomes a map from class id to its list (plus `rule`). The US file's five keys
read unchanged; its `classes` is added. `LicenseClass` becomes the class id, a string checked
against the file in force; `[regulatory] license_class` keeps its name and values. A class the
file does not know refuses transmission with a message naming the file's classes, as an unset
class does today. Power limits keep their `classes` list, now of the file's ids.

### 2.4 Automatic control in the file's own terms

`automatic` gains `allowed`:

* `"segments"`: only inside `segments` (the US shape, §97.221(b); `elsewhere` and
  `excluded_bands` keep their meaning);
* `"data"`: wherever the station may send data under its class;
* `"none"`: never.

An absent `allowed` reads as `"segments"`, so the US file is unchanged. `conditions` lists the
other conditions in the regulator's words (a remote-control link that is secure, a way to stop
transmission promptly) for Setup to show; Aether cannot check them and says so.

### 2.5 The decisions' words come from the file

The texts in `evaluate` that name the FCC or a Part 97 section take them from the file:
`authority_short` (`"FCC"`, `"Ofcom"`) and the `rule` fields. Where a rule has no field yet
(identification, test emissions), the file gains one (`identification`, `test_emission`); the US
file's values are the strings in code today, so its decisions read the same.

### 2.6 What RadioPost reads

RadioPost reads, from the file for its gateway's country:

* `automatic` (`allowed`, `segments`): where its gateway may answer, publish a window and call
  unattended, replacing `forwarding::segments`;
* `third_party`: `allowed` (`"none"`, `"arrangements"`, `"any"`), `own_prefixes`, and
  `arrangements` (`[{"prefixes": "VE, VO, VY", "country": "Canada"}]`) with `rule`, `source` and
  `as_of`, replacing `thirdparty::own_prefixes` and `arrangements`;
* `check`, to show its status beside the country in RadioPost Gateway's Setup.

The US file gains a `third_party` block holding exactly the list in `thirdparty.rs` today (the
ARRL's, read 2026-11-09). `third_party` is Aether's to carry and RadioPost's to use: Aether does
not pass mail.

### 2.7 Safe mode, where no file exists

The choice "none" becomes **safe mode**, shown in Setup as *No rules file for my country (safe
mode)*. It keeps today's single check (an identifier carries only the station's callsigns) and
adds one refusal: a transmission under automatic control (`[regulatory] control = "automatic"`)
is refused, `code` `safe_mode`, *TX BLOCKED: no rules file for this country, so no automatic
control*. Attended operation, local or remote, is the operator's to judge, as with "none" today.
In RadioPost, a gateway whose country has no file hands third-party mail to nobody and answers,
publishes and calls unattended nowhere, which is what an empty table does today, now said in
Setup in those words.

The configuration value stays `"none"`: no schema change. This changes what an automatically
controlled station on "none" does: it stops transmitting until a file for its country exists or
the operator runs it attended. The panel's Fault banner says so on the first refusal.

### 2.7a Safe mode as a value of its own (amended when built, 2026-12-25)

Building §2.7 found that `"none"` is not only the operator's "no profile": the daemon puts every
station keyed by an external program under it (`Config::regulatory_in_force`), because Aether
cannot read that program's dial, and gateways run that way under automatic control (RMS Trimode,
RadioPost Gateway with an external program keying). Relabelling `"none"` would have stopped them.
So `"none"` keeps its meaning and its behaviour, and safe mode is a new value, `[regulatory]
profile = "safe"`, offered in Setup as *No rules file for my country (safe mode)*. It needs a
control choice, as a file does, and no licence class. The refusal is as §2.7 says: under automatic
control a transmission a station begins itself is refused (`code` `safe_mode`); one the operator
sends by hand is not. No schema bump: an older build reads `"safe"` as a profile it does not know,
and transmits nothing, which errs the safe way.

### 2.8 Setup shows what the station may do

Setup step 1's rules fields gain a box, *What this station may do*, filled from a new control API
method `regulatory.view {class?}`: the file's name, status and checker; for the class chosen,
each band with its data segments, the power limit and the bandwidth limit; where automatic
control is allowed and its conditions; third-party traffic; and a link to the source for each
row (`source` and the `rule`). Safe mode shows its two sentences. The country list in Setup is
`profile::KNOWN` with each file's status beside its name.

RadioPost Gateway's Setup shows the same box for its country, from its copy of the file.

## 3. What this removes

* The five fixed fields of `Privileges` and the five variants of `LicenseClass`;
* the FCC's name and Part 97 section numbers in `evaluate`'s strings;
* `thirdparty::own_prefixes`, `thirdparty::arrangements` and `forwarding::segments`' match in
  RadioPost, replaced by the files.

## 4. Order of work

1. This ADR and RadioPost's design note (`docs/design/14-country-rules.md`).
2. Aether: format 2 read beside format 1, `check`, `classes`, `automatic.allowed`, words from the
   file, safe mode, `regulatory.view` and the Setup box; the manual. Every existing test passes
   with the US file unchanged but for its added blocks.
3. RadioPost: the files copied, `thirdparty` and `forwarding::segments` reading them, Setup's box,
   the server guide's regulator checklist and a GDPR note for post offices in Europe.
4. The UK draft from Ofcom's licence text, held to that text clause by clause, marked draft.

   Built 2026-12-25 as `uk-ofcom-ofw611.json`, from OFW611 (published 21 February 2024), before
   RadioPost's step 3. Three readings wait on a UK checker: third-party traffic as `any` (the
   licence has no third-party rule like §97.115, only Condition 6(19)'s "addressed to amateur
   stations"); automatic control wherever data is allowed, under Condition 6(11)'s unattended
   operation and 6(17)'s data station; and no automatic control on 5 MHz, from Note G's operator
   at the equipment. Building it made `data.max_bandwidth_hz` optional (no general limit in the
   UK) and made Save set `itu_region` to the file's.

## 5. Open

* Whether the US file is marked `checked` with the author as its checker. The author is a US
  licensee who has run it on the air since September 2026, but he has not checked it range by
  range. Until he says so it is a draft like any other.
* How a checked file stays checked when the regulator amends its rules: proposed, an amendment
  read into the file returns it to `draft` for the changed rows' sake.
