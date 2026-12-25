import { base } from '$app/paths';

export type Query = Record<string, string>;
const views=new Map<string,unknown>();
export function readRoute(url: URL, routeId: string, params: Record<string, string>) {
 const [, screen, entry, action] = routeId.split('/');
 return {
  screen: screen || 'overview',
  id: /^\d+$/.test(params.id ?? '') ? BigInt(params.id) : undefined,
  action: entry === 'new' ? 'new' : action || '',
  query: Object.fromEntries(url.searchParams),
 };
}
export function href(screen:string, id?:bigint|string|number, query:Query={}) {
 const params=new URLSearchParams(Object.entries(query).filter(([,v])=>v!==''&&v!=='all'));
 return `${base}/${screen}${id===undefined?'':`/${encodeURIComponent(String(id))}`}${params.size?`?${params}`:''}`;
}
export function rememberView(key:string,value:unknown) {
 views.set(key,value);
 try {sessionStorage.setItem(`iden:view:${key}`,JSON.stringify(value,(_,v)=>typeof v==='bigint'?{$bigint:String(v)}:v instanceof Uint8Array?{$bytes:Array.from(v)}:v));}catch{}
}
export function recalledView<T>(key:string):T|undefined {
 if(views.has(key))return views.get(key) as T;
 try {const raw=sessionStorage.getItem(`iden:view:${key}`);return raw?JSON.parse(raw,(_,v)=>v&&typeof v==='object'&&Object.keys(v).length===1&&typeof v.$bigint==='string'?BigInt(v.$bigint):v&&typeof v==='object'&&Object.keys(v).length===1&&Array.isArray(v.$bytes)?Uint8Array.from(v.$bytes):v):undefined;}catch{return undefined;}
}
