import assert from 'node:assert/strict';
import { PcmResampler } from '../public/pcm-resampler.js';

function sample(rate, frequency, block) {
  const chunks = [];
  const pcm = Float32Array.from({length:rate}, (_, i) => Math.sin(2*Math.PI*frequency*i/rate));
  const resampler = new PcmResampler(rate, bytes => chunks.push(bytes));
  for(let i=0;i<pcm.length;i+=block) resampler.push(pcm.subarray(i,i+block));
  const buffer = Buffer.concat(chunks.map(bytes=>Buffer.from(bytes)));
  const values = Array.from({length:buffer.length/2},(_,i)=>buffer.readInt16LE(i*2)/32768);
  return {buffer, rms:Math.sqrt(values.slice(720).reduce((n,v)=>n+v*v,0)/(values.length-720))};
}
for (const rate of [44100,48000]) {
  const tone = sample(rate,1000,128);
  assert.equal(tone.buffer.length,11*1440);
  assert.ok(tone.rms>.65 && tone.rms<.74, `passband RMS at ${rate}: ${tone.rms}`);
  assert.deepEqual(tone.buffer,sample(rate,1000,rate).buffer);
  const alias = sample(rate,6000,128);
  assert.ok(alias.rms<.02,`out-of-band RMS at ${rate}: ${alias.rms}`);
  console.log(`${rate} Hz: passband RMS=${tone.rms.toFixed(4)} out-of-band RMS=${alias.rms.toFixed(5)}`);
}
