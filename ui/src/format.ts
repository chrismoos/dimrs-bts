import type { Phone, Subscriber } from './gen/operations_pb';
const dateFields:Intl.DateTimeFormatOptions={year:'numeric',month:'short',day:'numeric',hour:'2-digit',minute:'2-digit',second:'2-digit',timeZoneName:'short'};
const dateFormat=new Intl.DateTimeFormat('en-US',dateFields);
const diagnosticDateFormat=new Intl.DateTimeFormat('en-US',{...dateFields,fractionalSecondDigits:3});
export const timestamp=(value:bigint,diagnostic=false)=>value?(diagnostic?diagnosticDateFormat:dateFormat).format(new Date(Number(value))):'Not recorded';
export const label=(value:string)=>value.toLowerCase().replaceAll('_',' ').replace(/^\w/,c=>c.toUpperCase());
export function phoneLabel(phone:Phone,subscribers:Subscriber[]) {
 const subscriber=subscribers.find(s=>s.id===phone.subscriberId);
 return [phone.subscriberName||subscriber?.name,phone.subscriberPhoneNumber||subscriber?.phoneNumber].filter(Boolean).join(' · ')||phone.identity||`Phone ${phone.id}`;
}

export function identitySource(value:string) {
 if(value.startsWith('operator unlinked'))return 'Unlinked manually';
 if(value.startsWith('operator'))return 'Linked manually';
 if(value.startsWith('decoded identity'))return 'Identity received from phone';
 return value?'Saved association':'Not linked';
}
