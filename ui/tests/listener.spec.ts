import {test,expect} from '@playwright/test';
import {create,toBinary,fromBinary} from '@bufbuild/protobuf';
import {ConsoleInputSchema,ConsoleUpdateSchema,SnapshotSchema,RegistrationListSchema,EmptySchema,DispatchAudioChunkSchema,Lifecycle,RegistrationService,RegistrationState} from '../src/gen/operations_pb';
function frame(bytes:Uint8Array){const header=Buffer.alloc(5);header.writeUInt32BE(bytes.length,1);return Buffer.concat([header,bytes]);}
function finish(bytes:Uint8Array){const trailer=Buffer.from('grpc-status: 0\r\n');const header=Buffer.alloc(5);header[0]=128;header.writeUInt32BE(trailer.length,1);return Buffer.concat([frame(bytes),header,trailer]);}
for(const action of ['audio','stop','navigate','change-group'])test(`talkgroup listener ${action}`,async({page})=>{
 let listened=0,pages=0,stopped=0;
 await page.routeWebSocket('**/_app/remote/**', socket => {
  const send = (update: Parameters<typeof create<typeof ConsoleUpdateSchema>>[1]) =>
    socket.send(Buffer.from(toBinary(ConsoleUpdateSchema,create(ConsoleUpdateSchema,update))));
  send({update:{case:'snapshot',value:create(SnapshotSchema,{lifecycle:Lifecycle.RUNNING})}});
  socket.onMessage(message => {
   const input=fromBinary(ConsoleInputSchema,Buffer.from(message)).request;
   if(input.case==='stopListening'){stopped++;return;}
   if(input.case!=='listen')return;
   listened++;
   expect(input.value.network).toBe('316-1');
   expect(input.value.groupId).toBe(1);
   if(action==='audio'){
    const audio=create(DispatchAudioChunkSchema,{sampleRateHz:8000,pcmS16le:new Uint8Array([0,64,0,192]),talkerId:1,dispatchId:5n});
    send({update:{case:'audio',value:audio}});
    send({update:{case:'listenError',value:'Audio stream ended'}});
   }
  });
 });
 await page.addInitScript(()=>{
  const state=window as any;state.audioClosed=0;state.audioStarts=[];
  state.AudioContext=class{
   state='running';currentTime=0;destination={};
   resume(){return Promise.resolve();}close(){state.audioClosed++;this.state='closed';return Promise.resolve();}
   createGain(){return {gain:{value:0},connect(){}};}
   createBuffer(_:number,length:number,rate:number){const values=new Float32Array(length);return {duration:length/rate,getChannelData:()=>values};}
   createBufferSource(){return {buffer:null as any,connect(){},onended:null,start(time:number){state.audioStarts.push({time,pcm:Array.from(this.buffer.getChannelData(0))});},stop(){}};}
  };
 });
 await page.route('**/iden.operations.v1.Operations/**',async route=>{
  const method=route.request().url().split('/').at(-1);
  let bytes=toBinary(EmptySchema,create(EmptySchema));
  if(method==='GetSnapshot'||method==='Watch')bytes=toBinary(SnapshotSchema,create(SnapshotSchema,{lifecycle:Lifecycle.RUNNING}));
  if(method==='ListRegistrations')bytes=toBinary(RegistrationListSchema,create(RegistrationListSchema,{registrations:[{network:'316-1',service:RegistrationService.DISPATCH,state:RegistrationState.REGISTERED,groupIds:[1,2]}]}));
  if(method==='StartDispatch'||method==='BeginDispatchSpeech')pages++;
  await route.fulfill({status:200,contentType:'application/grpc-web+proto',body:finish(bytes)}).catch(()=>{});
 });
 await page.goto('./dispatch');
 const listen=page.getByRole('button',{name:'Listen',exact:true});await expect(listen).toBeEnabled();
 expect(listened).toBe(0);await listen.click();await expect.poll(()=>listened).toBe(1);
 if(action==='audio'){
  await expect.poll(()=>page.evaluate(()=>(window as any).audioStarts.length)).toBe(1);
  expect(await page.evaluate(()=>(window as any).audioStarts[0].pcm)).toEqual([0.5,-0.5]);
  await expect(page.getByRole('alert')).toContainText('Audio stream ended');
 }else if(action==='stop')await page.getByRole('button',{name:'Stop listening'}).click();
 else if(action==='change-group')await page.getByLabel('Talkgroup ID').selectOption('2');
 else await page.getByRole('navigation',{name:'Console sections'}).getByRole('link',{name:'Overview',exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>(window as any).audioClosed)).toBe(1);
 expect(pages).toBe(0);await expect.poll(()=>stopped).toBe(1);
});
