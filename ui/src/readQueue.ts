import type {Interceptor} from '@connectrpc/connect';

const MAX_CONCURRENT_STORAGE_READS=2;

export function limitStorageReads(limit=MAX_CONCURRENT_STORAGE_READS):Interceptor {
 let active=0;
 const waiting:Array<()=>void>=[];
 function acquire(signal:AbortSignal):Promise<()=>void>{
  return new Promise((resolve,reject)=>{
   function abort(){const index=waiting.indexOf(start);if(index>=0)waiting.splice(index,1);reject(signal.reason||new DOMException('Request cancelled','AbortError'));}
   function start(){signal.removeEventListener('abort',abort);active++;resolve(()=>{active--;waiting.shift()?.();});}
   if(signal.aborted){abort();return;}
   if(active<limit)start();else{waiting.push(start);signal.addEventListener('abort',abort,{once:true});}
  });
 }
 return next=>async request=>{
  if(request.stream||!/^(List|Get)/.test(request.method.name))return next(request);
  const release=await acquire(request.signal);
  try{return await next(request);}finally{release();}
 };
}
