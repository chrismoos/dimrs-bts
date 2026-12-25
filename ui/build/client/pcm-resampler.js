import {PCM_SAMPLE_RATE_HZ as OUTPUT_RATE, AUDIO_CHUNK_SAMPLES as CHUNK_SAMPLES, PCM_BYTES_PER_SAMPLE, PCM_SIGNED_SCALE} from './audio-format.js';
const TAPS = 64;
const CUTOFF_HZ = 3400;
const MAX_NORMALIZED_CUTOFF = 0.45;
const HAMMING_ALPHA = 0.54;
const HAMMING_BETA = 0.46;

export class PcmResampler {
  constructor(inputRate, emit) {
    this.rate = inputRate;
    this.emit = emit;
    this.history = new Float32Array(TAPS);
    this.coefficients = new Float64Array(TAPS);
    this.at = 0;
    this.phase = 0;
    this.previous = 0;
    this.count = 0;
    this.energy = 0;
    this.chunk = new Int16Array(CHUNK_SAMPLES);
    const cutoff = Math.min(CUTOFF_HZ / inputRate, MAX_NORMALIZED_CUTOFF);
    let sum = 0;
    for (let i = 0; i < TAPS; i++) {
      const offset = i - (TAPS - 1) / 2;
      const sinc = Math.sin(2 * Math.PI * cutoff * offset) / (Math.PI * offset);
      const window = HAMMING_ALPHA - HAMMING_BETA * Math.cos(2 * Math.PI * i / (TAPS - 1));
      this.coefficients[i] = sinc * window;
      sum += this.coefficients[i];
    }
    for (let i = 0; i < TAPS; i++) this.coefficients[i] /= sum;
  }

  push(input) {
    for (const sample of input) {
      this.history[this.at] = Number.isFinite(sample) ? sample : 0;
      let filtered = 0;
      for (let tap = 0; tap < TAPS; tap++) {
        filtered += this.coefficients[tap] * this.history[(this.at - tap + TAPS) % TAPS];
      }
      this.at = (this.at + 1) % TAPS;
      this.phase += OUTPUT_RATE;
      if (this.phase >= this.rate) {
        this.phase -= this.rate;
        const fraction = 1 - this.phase / OUTPUT_RATE;
        const value = Math.max(-1, Math.min(1, this.previous + fraction * (filtered - this.previous)));
        this.chunk[this.count++] = Math.round(value * (value < 0 ? PCM_SIGNED_SCALE : PCM_SIGNED_SCALE - 1));
        this.energy += value * value;
        if (this.count === CHUNK_SAMPLES) {
          const bytes = new Uint8Array(CHUNK_SAMPLES * PCM_BYTES_PER_SAMPLE);
          const view = new DataView(bytes.buffer);
          for (let i = 0; i < CHUNK_SAMPLES; i++) view.setInt16(i * PCM_BYTES_PER_SAMPLE, this.chunk[i], true);
          this.emit(bytes, Math.sqrt(this.energy / CHUNK_SAMPLES));
          this.count = 0;
          this.energy = 0;
        }
      }
      this.previous = filtered;
    }
  }
}
