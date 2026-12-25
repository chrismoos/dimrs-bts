import {RECORD_LIST_PAGE_SIZE} from './constants';
import {CallState,DispatchState,RecordKind,SmsState} from './gen/operations_pb';
import {href,type Query} from './navigation';
import {label} from './format';
export const recordKind=(screen:string,query:Query={})=>screen==='calls'?RecordKind.CALL:screen==='sms'?(query.direction==='incoming'?RecordKind.INCOMING_SMS:RecordKind.SMS):screen==='dispatch'?RecordKind.DISPATCH:RecordKind.UNSPECIFIED;
const RECORD_NAMES:Partial<Record<RecordKind,string>>={[RecordKind.UNSPECIFIED]:'Record',[RecordKind.CALL]:'Call',[RecordKind.SMS]:'SMS',[RecordKind.INCOMING_SMS]:'Handset SMS',[RecordKind.DISPATCH]:'PTT call'};
export const recordName=(kind:RecordKind)=>RECORD_NAMES[kind]||'Record';
export const recordHref=(kind:RecordKind,id:bigint)=>href(kind===RecordKind.CALL?'calls':kind===RecordKind.DISPATCH?'dispatch':'sms',id,kind===RecordKind.INCOMING_SMS?{direction:'incoming'}:{});
export function stateLabel(kind:RecordKind,state:number){
 if(kind===RecordKind.INCOMING_SMS)return state===SmsState.FAILED?'Rejected':'Accepted';
 return label((kind===RecordKind.CALL?CallState[state]:kind===RecordKind.DISPATCH?DispatchState[state]:SmsState[state])||'Unknown');
}
export function recordQuery(screen:string,query:Query){
 return {kind:recordKind(screen,query),limit:RECORD_LIST_PAGE_SIZE,text:query.search||'',imsi:query.imsi||query.recipient||'',phoneId:query.phone?BigInt(query.phone):undefined,
 runId:query.run||'',sessionId:query.session||'',state:query.state?Number(query.state):undefined,
 groupId:query.group?Number(query.group):undefined,network:query.network||'',
 sinceUnixMs:query.from?BigInt(new Date(query.from).getTime()):undefined,untilUnixMs:query.until?BigInt(new Date(query.until).getTime()):undefined,
 relatedKind:query.recordKind?Number(query.recordKind):RecordKind.UNSPECIFIED,relatedId:query.record?BigInt(query.record):undefined,
 mobileOriginated:screen==='calls'&&query.direction?query.direction==='outgoing':undefined};
}
