import {useEffect,useRef,useState} from 'react'
import {invoke} from '@tauri-apps/api/core'
import type {Provider} from './models'

type Row={group:string,period:string,remaining:number,reset:string|null}
type Entry={rows:Row[],at:number}
type Cache=Partial<Record<Provider,Entry>>
const ttl=300_000

export function useQuotas(installed:Provider[],open:boolean){
 const [entries,setEntries]=useState<Cache>({})
 const cache=useRef<Cache>({})
 const pending=useRef(new Set<Provider>())
 useEffect(()=>{
   if(!open)return
   for(const provider of installed){
     const last=cache.current[provider]
     if(pending.current.has(provider)||(last&&Date.now()-last.at<ttl))continue
     pending.current.add(provider)
     if(last)setEntries(old=>({...old,[provider]:undefined}))
     invoke<Row[]>('usage',{provider}).catch(()=>[]).then(rows=>{
       pending.current.delete(provider)
       const entry={rows,at:Date.now()}
       cache.current[provider]=entry
       setEntries(old=>({...old,[provider]:entry}))
       setTimeout(()=>{
         if(cache.current[provider]!==entry)return
         delete cache.current[provider]
         setEntries(old=>({...old,[provider]:{rows:[],at:entry.at}}))
       },ttl)
     })
   }
 },[installed,open])
 return entries
}

const dateFormat=new Intl.DateTimeFormat('tr-TR',{day:'numeric',month:'short',hour:'2-digit',minute:'2-digit'})
function timestamp(value:string|null){
 return !value?NaN:/^\d+$/.test(value)?Number(value)*1000:Date.parse(value)
}
function percentage(n:number){
 if(n>0&&n<1)return '<%1'
 if(n<100&&n>99)return '>%99'
 return '%'+Math.round(n)
}
export function QuotaRows({entry}:{entry?:Entry}){
 const [now,setNow]=useState(Date.now)
 useEffect(()=>{
   const timer=setInterval(()=>setNow(Date.now()),15000)
   return ()=>clearInterval(timer)
 },[])
 if(!entry)return <div className="quota">Kota sorgulanıyor…</div>
 if(Date.now()-entry.at>=ttl)return <div className="quota">Güncellemek için menüyü yeniden aç.</div>
 if(!entry.rows.length)return <div className="quota">Kota bilgisi alınamadı.</div>
 return <div className="quota">{entry.rows.map(({group,period,remaining,reset},i)=>{
   const time=timestamp(reset)
   const label=[group,period].filter(Boolean).join(' · ')
   if(time<=now)return <div key={i}>{label} · Güncel bilgi için menüyü yeniden aç.</div>
   return <div key={i} className="quota-row">
     <span>{label}</span>
     <span className={'quota-track'+(remaining<15?' low':'')} aria-hidden="true"><i style={{width:remaining+'%'}}/></span>
     <strong>{percentage(remaining)} kaldı</strong>
     <span>{Number.isFinite(time)&&Math.abs(time)<=8.64e15?dateFormat.format(time)+' yenilenir':'Tarih bilinmiyor'}</span>
   </div>
 })}</div>
}
