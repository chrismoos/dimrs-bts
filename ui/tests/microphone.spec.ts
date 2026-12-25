import { test, expect } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { create, toBinary, fromBinary } from '@bufbuild/protobuf';
import { ConsoleInputSchema, ConsoleUpdateSchema, SnapshotSchema, RegistrationListSchema, DispatchCallSchema, DispatchCallListSchema, EmptySchema,
  Lifecycle, RegistrationService, RegistrationState, DispatchState } from '../src/gen/operations_pb';
import { DEFAULT_NETWORK_TALKER_ID } from '../src/constants';

function grpc(bytes: Uint8Array) {
  const frame = Buffer.alloc(5); frame.writeUInt32BE(bytes.length, 1);
  const trailer = Buffer.from('grpc-status: 0\r\n');
  const end = Buffer.alloc(5); end[0]=128; end.writeUInt32BE(trailer.length,1);
  return Buffer.concat([frame,bytes,end,trailer]);
}

for (const finish of ["navigate", "stop", "denied", "wav"]) {
  const denied = finish === "denied";
  const isWav = finish === "wav";
  test(isWav ? 'test WAV waits for grant and streams all PCM without microphone permission' : denied ? 'microphone permission denial does not page a talkgroup' : `microphone waits for grant, streams ordered PCM and stops on ${finish}`, async ({page}) => {
    let phase = DispatchState.PAGING;
    let begins = 0; let ends = 0;
    const chunks: {sequence:bigint; bytes:number; pcm:Buffer}[] = [];
    await page.addInitScript(({denied}) => {
      const state = window as any;
      state.microphoneTracksStopped = 0;
      state.microphoneRequests = 0;
      Object.defineProperty(navigator, 'mediaDevices', {configurable:true, value:{getUserMedia:async()=>{
        state.microphoneRequests++;
        if(denied) throw new DOMException('Microphone denied','NotAllowedError');
        return {getTracks:()=>[{stop:()=>state.microphoneTracksStopped++}]};
      }}});
      state.AudioContext = class {
        state='running'; destination={}; audioWorklet={addModule:async()=>{}};
        resume(){return Promise.resolve();}
        close(){this.state='closed';return Promise.resolve();}
        createMediaStreamSource(){return {connect(){},disconnect(){}};}
      };
      state.AudioWorkletNode = class {
        port: any={onmessage:null}; timer: ReturnType<typeof setInterval>;
        constructor(){this.timer=setInterval(()=>this.port.onmessage?.({data:{pcm:new Uint8Array(1440),rms:.05}}),90);}
        connect(){} disconnect(){clearInterval(this.timer);}
      };
    },{denied:denied||isWav});
    const call = () => create(DispatchCallSchema,{id:901n,network:'316-01',groupId:1,talkerId:2,durationMs:10000,state:phase,
      currentTalkerId:phase===DispatchState.GRANTED?DEFAULT_NETWORK_TALKER_ID:undefined,detail:'Microphone test'});
    await page.routeWebSocket('**/_app/remote/**', socket => {
      const send = (data: Parameters<typeof create<typeof ConsoleUpdateSchema>>[1]) =>
        socket.send(Buffer.from(toBinary(ConsoleUpdateSchema,create(ConsoleUpdateSchema,data))));
      send({update:{case:'snapshot',value:create(SnapshotSchema,{lifecycle:Lifecycle.RUNNING})}});
      socket.onMessage(message => {
        const input = fromBinary(ConsoleInputSchema,Buffer.from(message)).request;
        if (input.case !== 'audio') return;
        const request = input.value;
        expect(request.dispatchId).toBe(901n);
        chunks.push({sequence:request.sequence,bytes:request.pcmS16le.length,pcm:Buffer.from(request.pcmS16le)});
        send({update:{case:'upload',value:{dispatchId:request.dispatchId,sequence:request.sequence}}});
      });
    });
    await page.route('**/iden.operations.v1.Operations/**', async route => {
      const method = route.request().url().split('/').at(-1);
      let body: Uint8Array;
      if(method==='Watch' || method==='GetSnapshot') body=toBinary(SnapshotSchema,create(SnapshotSchema,{lifecycle:Lifecycle.RUNNING}));
      else if(method==='ListRegistrations') body=toBinary(RegistrationListSchema,create(RegistrationListSchema,{registrations:[{
        network:'316-01',service:RegistrationService.DISPATCH,state:RegistrationState.REGISTERED,groupIds:[1],
      }]}));
      else if(method==='ListDispatch') body=toBinary(DispatchCallListSchema,create(DispatchCallListSchema,{calls:begins?[call()]:[]}));
      else if(method==='GetDispatch') body=toBinary(DispatchCallSchema,call());
      else if(method==='BeginDispatchSpeech'){begins++;body=toBinary(DispatchCallSchema,call());}
      else if(method==='EndDispatch'){ends++;body=toBinary(DispatchCallSchema,call());}
      else body=toBinary(EmptySchema,create(EmptySchema));
      await route.fulfill({status:200,contentType:'application/grpc-web+proto',body:grpc(body)});
    });
    await page.goto('./dispatch');
    const speak = page.getByRole('button',{name:isWav?'Play test WAV':'Speak to talkgroup',exact:true});
    await expect(speak).toBeEnabled();
    await speak.click();
    if(denied) {
      await expect(page.getByRole('alert')).toContainText('Microphone denied');
      expect(begins).toBe(0);
      await expect(speak).toBeEnabled();
    } else {
      await expect(page.getByText('Paging talkgroup. Wait for the handset…')).toBeVisible();
      await page.waitForTimeout(300);
      expect(chunks).toHaveLength(0);
      phase=DispatchState.GRANTED;
      await expect(page.getByText(isWav?/Playing test WAV through the live encoder/:/Speak now — microphone is transmitting/)).toBeVisible();
      await expect.poll(()=>chunks.length).toBeGreaterThan(2);
      expect(chunks.every((chunk,index)=>chunk.bytes===1440 && chunk.sequence===BigInt(index))).toBe(true);
      if (isWav) {
        await expect.poll(()=>ends,{timeout:12000}).toBe(1);
        const raw=readFileSync('../assets/sample-sound.wav');
        const at=raw.indexOf(Buffer.from('data'));
        const pcm=raw.subarray(at+8,at+8+raw.readUInt32LE(at+4));
        const sent=Buffer.concat(chunks.map(chunk=>chunk.pcm));
        expect(chunks.length).toBe(Math.ceil(pcm.length/1440));
        expect(sent.subarray(0,pcm.length)).toEqual(pcm);
        expect(sent.subarray(pcm.length).every(value=>value===0)).toBe(true);
        expect(await page.evaluate(()=>(window as any).microphoneRequests)).toBe(0);
        await expect(page.getByText('Test WAV complete',{exact:true})).toBeVisible();
        return;
      }
      if (finish === 'navigate') await page.getByRole('navigation').getByRole('link',{name:'Events',exact:true}).click();
      else await page.getByRole('button',{name:'Stop microphone',exact:true}).click();
      await expect.poll(()=>ends).toBe(1);
      expect(await page.evaluate(()=>(window as any).microphoneTracksStopped)).toBeGreaterThan(0);
      const count=chunks.length;
      await page.waitForTimeout(300);
      expect(chunks).toHaveLength(count);
    }
  });
}


test('real audio worklet loads embedded assets and emits filtered little-endian PCM', async ({page}) => {
  await page.goto('./');
  await page.locator('body').click({position:{x:1,y:1}});
  const result = await page.evaluate(async () => {
    const context = new AudioContext({sampleRate:48000});
    try {
      await context.resume();
      await context.audioWorklet.addModule(new URL('./microphone-worklet.js',document.baseURI).href);
      const node = new AudioWorkletNode(context,'iden-microphone');
      const oscillator = context.createOscillator(); oscillator.frequency.value=1000;
      oscillator.connect(node); node.connect(context.destination);
      const samples = await new Promise<{bytes:number;rms:number;measuredRms:number}>((resolve,reject)=>{
        const timer = setTimeout(()=>reject(new Error('No PCM from audio worklet')),5000);
        let count=0;
        node.port.onmessage = event => {
          if(++count<3)return;
          clearTimeout(timer);
          const pcm=event.data.pcm as Uint8Array;
          const view=new DataView(pcm.buffer,pcm.byteOffset,pcm.byteLength);
          let energy=0;
          for(let i=0;i<pcm.length;i+=2)energy+=(view.getInt16(i,true)/32768)**2;
          resolve({bytes:pcm.length,rms:event.data.rms,measuredRms:Math.sqrt(energy/(pcm.length/2))});
        };
        oscillator.start();
      });
      oscillator.stop(); node.disconnect();
      return samples;
    } finally { await context.close(); }
  });
  expect(result.bytes).toBe(1440);
  expect(result.rms).toBeGreaterThan(.65);
  expect(result.rms).toBeLessThan(.74);
  expect(Math.abs(result.measuredRms-result.rms)).toBeLessThan(.001);
});
