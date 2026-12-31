import {useEffect,useRef,useState} from 'react'
import {invoke} from '@tauri-apps/api/core'

export type CatalogProvider={id:string,name:string,api:string,env:string|null,key_required:boolean}
const indexKey='apiCatalog.v1'

function cachedIndex():CatalogProvider[]{
  try{
    const list=JSON.parse(localStorage.getItem(indexKey)||'[]')
    return Array.isArray(list)?list:[]
  }catch{return []}
}

export function useCatalog(open:boolean){
  const [index,setIndex]=useState<CatalogProvider[]>(cachedIndex)
  const [loading,setLoading]=useState(false)
  const busy=useRef(false)
  function load(refresh=false){
    if(busy.current)return
    busy.current=true
    setLoading(true)
    void invoke<CatalogProvider[]>('api_catalog',{refresh}).then(list=>{
      if(!list.length)return
      setIndex(list)
      try{localStorage.setItem(indexKey,JSON.stringify(list))}catch{}
    }).catch(()=>{}).finally(()=>{busy.current=false;setLoading(false)})
  }
  useEffect(()=>{load()},[])
  useEffect(()=>{if(open)load()},[open])
  return {index,loading,reload:()=>load(true)}
}
