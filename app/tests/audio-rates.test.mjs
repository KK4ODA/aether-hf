import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const source = readFileSync(new URL("../ui/app.js", import.meta.url), "utf8");
const functions = source.slice(source.indexOf("function rateProblem("), source.indexOf("function writeConfig("));

function panel(devices, input = "RX", output = "TX") {
  const elements = Object.fromEntries(["dev-in", "dev-out", "rate-note", "audio-rate-note", "wz-profile"]
    .map((id) => [id, { value: id === "dev-in" ? input : id === "dev-out" ? output : "Manual" }]));
  const context = vm.createContext({
    devicesSeen: { devices },
    $: (id) => elements[id],
    markStep: () => {},
  });
  vm.runInContext(functions, context);
  return { elements, valid: vm.runInContext("checkRates()", context) };
}

test("DAX capture and TX at 24 kHz are accepted and explain conversion", () => {
  const { elements, valid } = panel([
    { name: "RX", input: true, input_rates: [24000] },
    { name: "TX", output: true, output_rates: [24000] },
  ]);
  assert.equal(valid, true);
  assert.equal(elements["rate-note"].hidden, true);
  assert.match(elements["audio-rate-note"].textContent, /24 kHz capture and playback/);
  assert.equal(elements["audio-rate-note"].hidden, false);
});

test("native and mixed device rates prefer 48 kHz and describe only the converted direction", () => {
  const { elements, valid } = panel([
    { name: "RX", input: true, input_rates: [24000, 48000] },
    { name: "TX", output: true, output_rates: [24000] },
  ]);
  assert.equal(valid, true);
  assert.match(elements["audio-rate-note"].textContent, /24 kHz playback:/);
  assert.doesNotMatch(elements["audio-rate-note"].textContent, /capture/);
});

test("unsupported rates still warn and default devices do not claim conversion", () => {
  const { elements, valid } = panel([{ name: "TX", output: true, output_rates: [44100] }]);
  assert.equal(valid, false);
  assert.match(elements["rate-note"].textContent, /44100/);
  assert.equal(elements["audio-rate-note"].hidden, true);
  const defaults = panel([], "", "");
  assert.equal(defaults.valid, true);
  assert.equal(defaults.elements["audio-rate-note"].hidden, true);
});

test("identically named Windows endpoints use the rates for the correct direction", () => {
  const { elements, valid } = panel([
    { name: "Duplex", input: true, input_rates: [48000] },
    { name: "Duplex", output: true, output_rates: [24000] },
  ], "Duplex", "Duplex");
  assert.equal(valid, true);
  assert.match(elements["audio-rate-note"].textContent, /24 kHz playback:/);
});
