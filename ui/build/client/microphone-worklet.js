import { PcmResampler } from './pcm-resampler.js';

class MicrophoneProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.resampler = new PcmResampler(sampleRate, (pcm, rms) => {
      this.port.postMessage({ pcm, rms }, [pcm.buffer]);
    });
  }
  process(inputs, outputs) {
    for (const channel of outputs[0] || []) channel.fill(0);
    const input = inputs[0]?.[0];
    if (input) this.resampler.push(input);
    return true;
  }
}
registerProcessor('iden-microphone', MicrophoneProcessor);
