import type {Metric} from './gen/operations_pb';

const metrics:Record<string,{label?:string;help:string;unit?:string}>={
 'CRC-19 valid':{label:'Access Bursts',help:'Random-access bursts that passed their CRC-19 integrity check during this run.'},
 'Channel requests':{help:'Valid handset channel requests handled by the control channel during this run.'},
 'Repeated assignments':{help:'Existing dedicated control-channel assignments repeated for a handset retry during this run.'},
 'Refused assignments':{help:'Channel requests refused because no dedicated control channel was available during this run.'},
 'Expired assignments':{help:'Dedicated control-channel assignments released after their hold timer expired during this run.'},
 'Assignments':{label:'Dedicated channels assigned',help:'Dedicated control-channel assignments made in response to handset access requests during this run.'},
 'Slots submitted':{label:'Downlink slots submitted',help:'Downlink slots submitted to the radio during this run. Submission does not confirm handset reception.'},
 'Speech units queued':{help:'Encoded call speech units queued for transmission during this run.'},
 'Speech units scheduled':{help:'Encoded call speech units placed in downlink slots during this run.'},
 'Dispatch speech units queued':{label:'PTT speech units queued',help:'Encoded talkgroup speech units queued for transmission during this run.'},
 'Dispatch speech units scheduled':{label:'PTT speech units scheduled',help:'Encoded talkgroup speech units placed in downlink slots during this run.'},
};
export function metricLabel(row:Metric):string{
 return metrics[row.name]?.label||row.name;
}
export function metricUnit(row:Metric):string{
 return metrics[row.name]?.unit??row.unit;
}
export function metricHelp(row:Metric):string{
 const definition=metrics[row.name]?.help;
 if(definition)return definition+(row.unavailableReason?` Unavailable: ${row.unavailableReason.replace(/\.$/,'')}.`:'');
 if(row.unavailableReason)return row.unavailableReason;
 if(row.provenance.startsWith('configur'))return 'Value from the YAML configuration. Changes take effect when the cell starts.';
 if(['runtime','receiver','control','service','codec','interconnect speech relay','dispatch encoded speech relay'].includes(row.provenance))return '';
 return row.provenance;
}
