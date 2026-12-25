import {PCM_SAMPLE_RATE_HZ, PCM_CHANNELS, PCM_BITS_PER_SAMPLE, PCM_BYTES_PER_SAMPLE} from '../public/audio-format.js';
import testWavUrl from '../../assets/sample-sound.wav?url';
const RIFF_HEADER_BYTES=12;
const RIFF_FORMAT_OFFSET=8;
const CHUNK_HEADER_BYTES=8;
const CHUNK_LENGTH_OFFSET=4;
const FOURCC_BYTES=4;
const RIFF_CHUNK_ALIGNMENT_BYTES=2;
const PCM_FORMAT_BYTES=16;
const PCM_FORMAT_TAG=1;
const FORMAT_TAG_OFFSET=0;
const CHANNEL_COUNT_OFFSET=2;
const SAMPLE_RATE_OFFSET=4;
const BITS_PER_SAMPLE_OFFSET=14;
const MAX_WAV_DURATION_SECONDS=9;

export async function loadTestWav(signal: AbortSignal): Promise<Uint8Array> {
  const response = await fetch(testWavUrl, {signal});
  if (!response.ok) throw new Error(`Loading test WAV failed (${response.status}).`);
  const buffer = await response.arrayBuffer();
  const view = new DataView(buffer);
  const name = (at:number) => String.fromCharCode(...new Uint8Array(buffer, at, FOURCC_BYTES));
  if (buffer.byteLength < RIFF_HEADER_BYTES || name(0)!=='RIFF' || name(RIFF_FORMAT_OFFSET)!=='WAVE') throw new Error('Invalid test WAV header.');
  let validFormat = false;
  let pcm: Uint8Array | undefined;
  for (let at=RIFF_HEADER_BYTES;at+CHUNK_HEADER_BYTES<=buffer.byteLength;) {
    const length=view.getUint32(at+CHUNK_LENGTH_OFFSET,true);
    if (at+CHUNK_HEADER_BYTES+length>buffer.byteLength) throw new Error('Truncated test WAV.');
    if (name(at)==='fmt ') {
      const data=at+CHUNK_HEADER_BYTES;
      validFormat=length>=PCM_FORMAT_BYTES && view.getUint16(data+FORMAT_TAG_OFFSET,true)===PCM_FORMAT_TAG
        && view.getUint16(data+CHANNEL_COUNT_OFFSET,true)===PCM_CHANNELS
        && view.getUint32(data+SAMPLE_RATE_OFFSET,true)===PCM_SAMPLE_RATE_HZ
        && view.getUint16(data+BITS_PER_SAMPLE_OFFSET,true)===PCM_BITS_PER_SAMPLE;
    }
    if (name(at)==='data') pcm=new Uint8Array(buffer,at+CHUNK_HEADER_BYTES,length);
    at+=CHUNK_HEADER_BYTES+length+(length%RIFF_CHUNK_ALIGNMENT_BYTES);
  }
  if (!validFormat || !pcm?.length || pcm.length%PCM_BYTES_PER_SAMPLE || pcm.length>PCM_SAMPLE_RATE_HZ*PCM_BYTES_PER_SAMPLE*MAX_WAV_DURATION_SECONDS) {
    throw new Error('Test WAV requires mono 8000 Hz 16-bit PCM of at most nine seconds.');
  }
  return pcm;
}
