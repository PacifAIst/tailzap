// Changes the voice, in the browser's sound thread. The program is written in Rust: crates/tz-voice.
import "./decoder.js";
import { initSync, Mouth } from "./tz_voice.js";

registerProcessor("tailzap-voice", class extends AudioWorkletProcessor {
  constructor({ processorOptions: { program, voice } }) {
    super();
    this.memory = initSync({ module: new WebAssembly.Module(program) }).memory;
    this.mouth = new Mouth(voice, sampleRate);
  }

  process([[input]], [[output]]) {
    // Here, a voice is a few numbers in the memory of the program.
    const samples = new Float32Array(this.memory.buffer, this.mouth.samples, output.length);
    if (input) samples.set(input);
    else samples.fill(0);
    this.mouth.change(output.length);
    output.set(samples);
    return true;
  }
});
