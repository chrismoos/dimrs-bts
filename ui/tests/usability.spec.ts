import {test,expect,type Page} from '@playwright/test';
import {create,toBinary,fromBinary} from '@bufbuild/protobuf';
import {ConsoleUpdateSchema,SnapshotSchema,EmptySchema,SubscriberListSchema,PhoneSchema,PhoneListSchema,MessagePageSchema,MessageQuerySchema,L3MessageSchema,EventPageSchema,EventQuerySchema,RegistrationListSchema,RecordDetailSchema,RecordRequestSchema,RecordPageSchema,RecordQuerySchema,RecordKind,CallState,DispatchState,EventLevel,RegistrationService,RegistrationState,DecodeStatus,Direction,Lifecycle,IdentityKind} from '../src/gen/operations_pb';

function grpc(bytes:Uint8Array){const header=Buffer.alloc(5);header.writeUInt32BE(bytes.length,1);const trailers=Buffer.from('grpc-status: 0\r\n');const end=Buffer.alloc(5);end[0]=128;end.writeUInt32BE(trailers.length,1);return Buffer.concat([header,bytes,end,trailers]);}
async function fixture(page:Page,slowReads=false){
 const storage={active:0,max:0,rejected:0};
 const queries:ReturnType<typeof fromBinary<typeof MessageQuerySchema>>[]=[];
 const eventQueries:ReturnType<typeof fromBinary<typeof EventQuerySchema>>[]=[];
 const recordQueries:ReturnType<typeof fromBinary<typeof RecordQuerySchema>>[]=[];
 let added=0;
 await page.routeWebSocket('**/_app/remote/**', socket => {
  const snapshot=create(SnapshotSchema,{lifecycle:Lifecycle.STOPPED,runId:'run-A',unixMs:BigInt(Date.now())});
  socket.send(Buffer.from(toBinary(ConsoleUpdateSchema,create(ConsoleUpdateSchema,{update:{case:'snapshot',value:snapshot}}))));
 });
 await page.route('**/iden.operations.v1.Operations/**',async route=>{
  const method=route.request().url().split('/').at(-1);
  const read=slowReads&&/^(List|Get)/.test(method||'');
  if(read){storage.active++;storage.max=Math.max(storage.max,storage.active);if(storage.active>4)storage.rejected++;await new Promise(resolve=>setTimeout(resolve,40));}
  const request=route.request().postDataBuffer();
  const payload=request?.subarray(5) || new Uint8Array();
  let body=toBinary(EmptySchema,create(EmptySchema));
  if(method==='Watch'||method==='GetSnapshot')body=toBinary(SnapshotSchema,create(SnapshotSchema,{lifecycle:Lifecycle.STOPPED,runId:'run-A',unixMs:BigInt(Date.now())}));
  if(method==='ListSubscribers')body=toBinary(SubscriberListSchema,create(SubscriberListSchema,{subscribers:[{id:1n,name:'Alice',phoneNumber:'1001',identityKind:IdentityKind.IMSI,identity:'316010123450001',imsi:'316010123450001',enabled:true}]}));
  if(method==='ListPhones')body=toBinary(PhoneListSchema,create(PhoneListSchema,{phones:[{id:8n,identity:'316010123450001',imsi:'316010123450001',identityKind:IdentityKind.IMSI,subscriberId:1n,subscriberName:'Alice',associationEvidence:'decoded identity with scoped session evidence',sessionId:'session-A',runId:'run-A'}]}));
  if(method==='GetPhone')body=toBinary(PhoneSchema,create(PhoneSchema,{id:8n,identity:'316010123450001',imsi:'316010123450001',identityKind:IdentityKind.IMSI,subscriberId:1n,subscriberName:'Alice',associationEvidence:'decoded identity with scoped session evidence',sessionId:'session-A',runId:'run-A'}));
  if(method==='ListRegistrations')body=toBinary(RegistrationListSchema,create(RegistrationListSchema,{registrations:[{id:1n,imsi:'316010123450001',network:'316-1',service:RegistrationService.DISPATCH,state:RegistrationState.REGISTERED,individualId:1,groupIds:[1],unixMs:1792180000000n}]}));
  if(method==='ListMessages'){
   const q=fromBinary(MessageQuerySchema,payload);queries.push(q);
   const id=q.beforeId?9n:11n;
   body=toBinary(MessagePageSchema,create(MessagePageSchema,{messages:q.afterId?[]:[{id,unixMs:1792180000000n,name:q.beforeId?'Older message':'Registration request',phoneId:8n,sessionId:'session-A',runId:'run-A',channel:'DCCH',direction:Direction.UPLINK,decodeStatus:DecodeStatus.DECODED}],nextBeforeId:q.beforeId?undefined:11n,totalMatches:BigInt(q.afterId?added:2)}));
  }
  if(method==='GetMessage')body=toBinary(L3MessageSchema,create(L3MessageSchema,{id:11n,unixMs:1792180000000n,name:'Registration request',phoneId:8n,sessionId:'session-A',runId:'run-A',channel:'DCCH',direction:Direction.UPLINK,slotNumber:123,sampleIndex:567n,decodeStatus:DecodeStatus.DECODED,decoded:{identity:'316010123450001'},rawPdu:new Uint8Array([5,8])}));
  if(method==='GetRecord'){
   const q=fromBinary(RecordRequestSchema,payload);
   body=toBinary(RecordDetailSchema,create(RecordDetailSchema,{kind:q.kind,id:q.id,capture:q.kind===RecordKind.CAPTURE?{id:q.id,path:'captures/example.wav',samples:1600000n,sampleRateHz:800000,trigger:'random_access',fileAvailable:false,metadataJson:new TextEncoder().encode('{"trigger":"random_access"}')}:undefined,media:[{sessionId:'sip-a',runId:'run-A',sampledUnixMs:1792180000123n,rtpRxPackets:444n,rtpTxPackets:476n,rtpMissingPackets:2n,gatewayVoiceFrames:196n,codec:'Pcmu',idleMs:13n}],call:{id:q.id,recipientImsi:'316010123450001',callerNumber:'1001',calledNumber:'1002',state:CallState.ENDED,detail:'Handset released the call'},nextBeforeActivityId:q.beforeActivityId?undefined:2n,activity:[{id:q.beforeActivityId?1n:2n,unixMs:1792180000000n,state:CallState.ENDED,detail:q.beforeActivityId?'Older saved transition':'Saved before transition logging',historical:true}],sessions:[{runId:'run-A',sessionId:'session-A',role:'control'}],links:[{kind:RecordKind.CALL,id:701n,label:'Other call leg'}]}));
  }
  if(method==='ListRecords'){
   const q=fromBinary(RecordQuerySchema,payload);recordQueries.push(q);
   body=toBinary(RecordPageSchema,create(RecordPageSchema,{dispatch:q.kind===RecordKind.DISPATCH?[{id:q.beforeId?899n:900n+BigInt(q.state||q.states[0]||0),network:'316-1',groupId:1,talkerId:16777214,currentTalkerId:2,state:q.state??q.states[0]??DispatchState.ENDED,detail:'Recorded group state'}]:[],calls:q.kind!==RecordKind.CALL||q.afterId?[]:[{id:700n+BigInt(q.state||q.states[0]||0),recipientImsi:'316010123450001',state:q.state??q.states[0]??CallState.ENDED}],nextBeforeId:q.kind===RecordKind.DISPATCH&&!q.beforeId&&q.state===undefined?900n:undefined,totalMatches:BigInt(q.afterId?added:q.kind===RecordKind.CALL||q.kind===RecordKind.DISPATCH?1:0)}));
  }
  if(method==='ListEvents'){eventQueries.push(fromBinary(EventQuerySchema,payload));body=toBinary(EventPageSchema,create(EventPageSchema,{events:slowReads?[{id:1n,runId:'run-A',unixMs:1792180000453n,level:EventLevel.WARNING,message:'Example warning.'}]:[]}));}
  await route.fulfill({status:200,contentType:'application/grpc-web+proto',body:grpc(body)});
  if(read)storage.active--;
 });
 return {queries,eventQueries,recordQueries,storage,add:(n:number)=>added=n};
}

test('journal filters survive reload, restore scroll on Back, and link named phones',async({page})=>{
 const {queries}=await fixture(page);
 await page.goto('./messages?run=run-A&session=session-A&channel=DCCH&protocol=5&broadcasts=hide');
 await expect(page.getByLabel('Channel',{exact:true})).toHaveValue('DCCH');
 await expect(page.getByLabel('Protocol',{exact:true})).toHaveValue('5');
 await expect(page.getByRole('link',{name:'Alice · 1001',exact:true})).toBeVisible();
 await expect.poll(()=>queries.at(-1)).toMatchObject({runId:'run-A',sessionId:'session-A',channel:'DCCH',protocol:'5',hideBroadcasts:true});
 await page.getByRole('button',{name:'Older →',exact:true}).click();
 await expect(page).toHaveURL(/before=11/);
 await expect(page.getByRole('link',{name:'Older message',exact:true})).toBeVisible();
 await page.evaluate(()=>window.scrollTo(0,180));
 const savedScroll=await page.evaluate(()=>window.scrollY);
 await page.getByRole('link',{name:'Older message',exact:true}).click();
 await expect(page.getByRole('heading',{name:'Decoded fields',exact:true})).toBeVisible();
 await expect(page.getByText('316010123450001',{exact:true})).toBeVisible();
 await page.goBack();
 await expect(page.getByRole('link',{name:'Older message',exact:true})).toBeVisible();
 await expect.poll(()=>page.evaluate(()=>window.scrollY)).toBe(savedScroll);
 await page.reload();
 await expect(page.getByLabel('Session',{exact:true})).toHaveValue('session-A');
});

test('event filters and severity presets are shareable and sent to the API',async({page})=>{
 const {eventQueries}=await fixture(page);
 await page.goto('./events?run=run-A&component=dimrs_bts%3A%3Aruntime&severity=2&minimum=true');
 await expect(page.getByLabel('Component',{exact:true})).toHaveValue('dimrs_bts::runtime');
 await expect.poll(()=>eventQueries.at(-1)).toMatchObject({runId:'run-A',component:'dimrs_bts::runtime',level:2,minimumLevel:true});
 await page.getByRole('button',{name:'Registration failures',exact:true}).click();
 await expect(page).toHaveURL(/search=registration/);
 await expect(page.getByLabel('Search',{exact:true})).toHaveValue('registration');
});

test('operational health separates a stopped cell from the console connection',async({page})=>{
 await fixture(page);await page.goto('./overview');
 const health=page.getByLabel('Operational health');
 await expect(health).toContainText('Console Connected');
 await expect(health).toContainText('BTS Stopped');
 await expect(health).toContainText('Last decoded uplink Not recorded');
});

test('phone actions carry a stable recipient and expose a searchable handset picker',async({page})=>{
 await fixture(page);await page.goto('./phones/8');
 await page.getByRole('link',{name:'Send SMS to this phone',exact:true}).click();
 await expect(page).toHaveURL(/recipient=316010123450001/);
 await expect(page.getByLabel('Choose handset',{exact:true})).toHaveValue('316010123450001');
 await page.getByLabel('Find recipient',{exact:true}).fill('1001');
 await expect(page.getByLabel('Choose handset',{exact:true}).locator('option')).toContainText(['Select a handset','Alice · 1001']);
 await page.getByRole('button',{name:'Enter IMSI manually',exact:true}).click();
 await expect(page.getByRole('textbox',{name:'Recipient IMSI',exact:true})).toHaveValue('316010123450001');
 expect(await page.getByRole('textbox',{name:'Recipient IMSI',exact:true}).evaluate((input:HTMLInputElement)=>input.checkValidity())).toBe(true);
 await page.getByRole('textbox',{name:'Recipient IMSI',exact:true}).fill('31601012345000');
 expect(await page.getByRole('textbox',{name:'Recipient IMSI',exact:true}).evaluate((input:HTMLInputElement)=>input.checkValidity())).toBe(false);
});


test('old call deep links open directly and retain exact L3 and peer-leg links',async({page})=>{
 await fixture(page);await page.goto('./calls/700');
 await expect(page.getByRole('heading',{name:'Call #700',exact:true})).toBeVisible();
 await expect(page.getByText('Historical snapshot',{exact:true})).toBeVisible();
 await expect(page.getByRole('link',{name:'Other call leg · Call #701',exact:true})).toHaveAttribute('href','/calls/701');
 await page.getByRole('link',{name:'All L3 messages for this record',exact:true}).click();
 await expect(page).toHaveURL(/recordKind=1&record=700/);
});

test('talkgroup deep link shows scoped members, audio controls and linked history',async({page})=>{
 await fixture(page);await page.goto('./talkgroups/1?network=316-1');
 await expect(page.getByRole('heading',{name:'Talkgroup 1',exact:true})).toBeVisible();
 await expect(page.getByRole('heading',{name:'Registered members',exact:true})).toBeVisible();
 await expect(page.getByRole('link',{name:'PTT call #903',exact:true})).toBeVisible();
 await expect(page.getByRole('link',{name:'Alice · 1001',exact:true})).toBeVisible();
 await expect(page.getByRole('link',{name:'PTT #900',exact:true})).toHaveAttribute('href','/dispatch/900');
 await expect(page.getByRole('button',{name:'Play test WAV',exact:true})).toBeDisabled();
 await page.getByText('Advanced signaling',{exact:true}).click();
 await expect(page.getByLabel('Network talker ID',{exact:true})).toHaveValue('16777214');
});


test('phone troubleshooting requests exact phone scope and links paging results',async({page})=>{
 const {recordQueries,eventQueries,queries}=await fixture(page);await page.goto('./phones/8');
 await expect(page.getByRole('region',{name:'Phone activity'})).toBeVisible();
 await expect(page.getByText('Identity received from phone',{exact:true})).toBeVisible();
 await expect(page.getByRole('heading',{name:'Recent calls and paging results',exact:true})).toBeVisible();
 await expect(page.getByRole('heading',{name:'L3',exact:true})).toBeVisible();
 await expect.poll(()=>queries.find(query=>query.phoneId===8n&&query.limit===50)?.hideBroadcasts).toBe(true);
 await page.getByRole('button',{name:'About Session',exact:true}).click();
 await expect(page.getByText(/A BTS grouping for one channel assignment/)).toBeVisible();
 await expect(page.getByRole('link',{name:'Call #700',exact:true})).toHaveAttribute('href','/calls/700');
 await expect.poll(()=>recordQueries.filter(query=>query.phoneId===8n).map(query=>query.kind)).toEqual(expect.arrayContaining([RecordKind.CALL,RecordKind.SMS,RecordKind.DISPATCH]));
 await page.getByRole('link',{name:'All events for this phone',exact:true}).click();
 await expect(page.getByLabel('Event phone',{exact:true})).toHaveValue('8');
 await expect.poll(()=>eventQueries.at(-1)?.phoneId).toBe(8n);
});

test('overview prioritizes active states before L3',async({page})=>{
 const {recordQueries,queries}=await fixture(page);await page.goto('./overview');
 await expect(page.getByRole('region',{name:'Active operations'})).toBeVisible();
 await expect.poll(()=>recordQueries.find(query=>query.kind===RecordKind.CALL)?.states).toEqual(expect.arrayContaining([CallState.QUEUED,CallState.PAGING,CallState.SETUP,CallState.RINGING,CallState.CLEARING,CallState.CAPTURING,CallState.CONNECTED]));
 await expect.poll(()=>queries.at(-1)?.hideBroadcasts).toBe(true);
 const activity=await page.getByRole('region',{name:'Active operations'}).boundingBox();
 const journal=await page.getByRole('heading',{name:'Latest L3 messages',exact:true}).boundingBox();
 expect(activity!.y).toBeLessThan(journal!.y);
});


test('call audio diagnostics distinguish measured packets from handset playback',async({page})=>{
 await fixture(page);await page.goto('./calls/700');
 const diagnostics=page.getByRole('region',{name:'SIP audio diagnostics'});
 await expect(diagnostics).toContainText('444 received');
 await expect(diagnostics).toContainText('476 sent');
 await expect(diagnostics).toContainText('2 missing');
 await expect(diagnostics).toContainText('196 frames generated');
 await expect(diagnostics).toContainText('may precede its final packets');
 await expect(diagnostics).toContainText('do not confirm that a handset played the audio');
 await diagnostics.getByText('Media endpoints and session',{exact:true}).click();
 await expect(diagnostics).toContainText('sip-a');
});


test('compact console remains usable on a narrow screen',async({page},testInfo)=>{
 await page.setViewportSize({width:390,height:844});await fixture(page);await page.goto('./messages');
 await expect(page.getByRole('link',{name:'Registration request',exact:true})).toBeVisible();
 expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
 await page.screenshot({path:testInfo.outputPath('current-mobile.png'),fullPage:true});
 await page.setViewportSize({width:1280,height:900});await page.goto('./overview');
 await expect(page.getByRole('region',{name:'Active operations'})).toBeVisible();
 await page.screenshot({path:testInfo.outputPath('current-overview.png'),fullPage:true});
});


test('older detail transitions survive peer navigation, Back and reload',async({page})=>{
 await fixture(page);await page.goto('./calls/700');
 await page.getByRole('button',{name:'Older transitions',exact:true}).click();
 await expect(page.getByText('Older saved transition',{exact:true})).toBeVisible();
 await page.getByRole('link',{name:'Other call leg · Call #701',exact:true}).click();
 await expect(page.locator('h1')).toHaveText('Call #701');
 await page.goBack();
 await expect(page.getByText('Older saved transition',{exact:true})).toBeVisible();
 await page.reload();
 await expect(page.getByText('Older saved transition',{exact:true})).toBeVisible();
});

test('talkgroup history pages survive linked-record navigation and Back',async({page})=>{
 await fixture(page);await page.goto('./talkgroups/1?network=316-1');
 await page.getByRole('button',{name:'Older →',exact:true}).click();
 await expect(page.getByRole('link',{name:'PTT #899',exact:true})).toBeVisible();
 await page.getByRole('link',{name:'PTT #899',exact:true}).click();
 await expect(page.locator('h1')).toHaveText('PTT call #899');
 await page.goBack();
 await expect(page.getByRole('link',{name:'PTT #899',exact:true})).toBeVisible();
});

test('filters and identity copy work from the keyboard',async({page,context})=>{
 await context.grantPermissions(['clipboard-read','clipboard-write']);
 await fixture(page);await page.goto('./messages');
 const search=page.getByLabel('Search',{exact:true});await search.focus();await page.keyboard.press('Tab');
 await expect(page.getByRole('combobox',{name:'Direction',exact:true})).toBeFocused();
 const advanced=page.getByText('Channel, run and session',{exact:true});await advanced.focus();await page.keyboard.press('Enter');
 await expect(page.getByLabel('Session',{exact:true})).toBeVisible();
 await page.goto('./phones/8');
 const copy=page.getByRole('button',{name:'Copy phone identity',exact:true});await copy.focus();
 expect(await copy.evaluate(element=>getComputedStyle(element).outlineStyle)).not.toBe('none');
 await page.keyboard.press('Enter');
 await expect(copy).toHaveText('Copied');
 expect(await page.evaluate(()=>navigator.clipboard.readText())).toBe('316010123450001');
});


test('overview keeps activity stable across snapshots and bounds storage reads',async({page})=>{
 const state=await fixture(page,true);
 await page.goto('./overview');
 await expect(page.getByRole('region',{name:'Active operations'})).toContainText('Active calls · 1');
 await expect.poll(()=>state.recordQueries.length).toBe(3);
 const activity=page.getByRole('heading',{name:'Active calls · 1',exact:true});
 await activity.evaluate(element=>element.setAttribute('data-stability','kept'));
 await page.waitForTimeout(2700);
 await expect(activity).toHaveAttribute('data-stability','kept');
 expect(state.recordQueries).toHaveLength(3);
 expect(state.eventQueries).toHaveLength(0);
 expect(state.storage.max).toBeLessThanOrEqual(2);
 expect(state.storage.rejected).toBe(0);
 await expect(page.getByRole('alert')).toHaveCount(0);
});

test('Back does not restore an empty view saved before its first response',async({page})=>{
 await fixture(page,true);
 let release!:()=>void;
 const firstResponse=new Promise<void>(resolve=>release=resolve);
 let requests=0;
 await page.route('**/iden.operations.v1.Operations/ListEvents',async route=>{
  if(++requests===1)await firstResponse;
  await route.fallback();
 });
 await page.goto('./events');
 await expect(page.getByRole('heading',{name:'Events',level:1,exact:true})).toBeVisible();
 await page.goto('./messages');release();
 await page.goBack();
 await expect(page.getByText('Example warning.',{exact:false})).toBeVisible();
 await expect(page.getByRole('alert')).toHaveCount(0);
});


test('message source identifies its channel and slot',async({page})=>{
 await fixture(page);await page.goto('./messages/11');
 await expect(page.getByText('Uplink DCCH · slot 123 · sample 567',{exact:true})).toBeVisible();
 await page.getByRole('button',{name:'About Session',exact:true}).click();
 await expect(page.getByText(/A BTS grouping for one channel assignment/)).toBeVisible();
});

 test('phone subscriber creation prefills the observed identity',async({page})=>{
 await fixture(page);
 await page.route('**/iden.operations.v1.Operations/GetPhone',async route=>{const body=toBinary(PhoneSchema,create(PhoneSchema,{id:8n,identity:'316010123450001',identityKind:IdentityKind.IMSI}));await route.fulfill({status:200,contentType:'application/grpc-web+proto',body:grpc(body)});});
 await page.goto('./phones/8');
 await page.getByRole('link',{name:'Create subscriber',exact:true}).click();
 await expect(page.getByRole('textbox',{name:/^Identity/})).toHaveValue('316010123450001');
 await expect(page.getByLabel('Allow registration')).toBeChecked();
 });
