import { base } from '$app/paths';
export class Microphone {
  private node?: AudioWorkletNode;
  private source?: MediaStreamAudioSourceNode;
  private context?: AudioContext;
  private stream?: MediaStream;
  private stopped = false;

  async open(onAudio: (pcm: Uint8Array, rms: number) => void) {
    if (!window.isSecureContext || !navigator.mediaDevices?.getUserMedia) {
      throw new Error('Microphone access requires HTTPS or localhost.');
    }
    try {
      this.context = new AudioContext();
      await this.context.resume();
      if (this.stopped) return;
      this.stream = await navigator.mediaDevices.getUserMedia({ audio: {
        channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true,
      } });
      if (this.stopped) { this.stop(); return; }
      await this.context.audioWorklet.addModule(new URL(`${base}/microphone-worklet.js`, location.origin).href);
      if (this.stopped) { this.stop(); return; }
      this.node = new AudioWorkletNode(this.context, 'iden-microphone', { channelCount: 1 });
      this.node.port.onmessage = event => {
        if (!this.stopped) onAudio(event.data.pcm, event.data.rms);
      };
      this.source = this.context.createMediaStreamSource(this.stream);
      this.source.connect(this.node);
      this.node.connect(this.context.destination);
      await this.context.resume();
      if (this.stopped) this.stop();
    } catch (error) { this.stop(); throw error; }
  }

  stop() {
    this.stopped = true;
    if (this.node) { this.node.port.onmessage = null; this.node.disconnect(); }
    this.source?.disconnect();
    this.stream?.getTracks().forEach(track => track.stop());
    if (this.context && this.context.state !== 'closed') void this.context.close();
  }
}
