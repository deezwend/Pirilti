import {invoke} from '@tauri-apps/api/core'
import {useLayoutEffect,useState} from 'react'
import pack0 from './locales/tr.json'
import pack1 from './locales/en.json'
import pack2 from './locales/de.json'
import pack3 from './locales/fr.json'
import pack4 from './locales/es.json'
import pack5 from './locales/pt.json'
import pack6 from './locales/it.json'
import pack8 from './locales/uk.json'
import pack9 from './locales/ar.json'
import pack10 from './locales/ja.json'
import pack11 from './locales/ko.json'
import pack12 from './locales/zh-CN.json'
import pack13 from './locales/zh-TW.json'
import pack14 from './locales/pl.json'

const packs = {
 'tr':pack0,
 'en':pack1,
 'de':pack2,
 'fr':pack3,
 'es':pack4,
 'pt':pack5,
 'it':pack6,
 'uk':pack8,
 'ar':pack9,
 'ja':pack10,
 'ko':pack11,
 'zh-CN':pack12,
 'zh-TW':pack13,
 'pl':pack14,
} satisfies Record<string,typeof pack1>
export type Lang=keyof typeof packs
export const languages:Record<Lang,string>={
 ar:'العربية',de:'Deutsch',en:'English',es:'Español',fr:'Français',it:'Italiano',ja:'日本語',ko:'한국어',pl:'Polski',pt:'Português',tr:'Türkçe',uk:'Українська','zh-CN':'简体中文','zh-TW':'繁體中文'
}
export function resolveLanguage(tag:string):Lang{
 try{
   const locale=new Intl.Locale(tag.replaceAll('_','-'))
   if(locale.language==='zh')return locale.maximize().script==='Hant'?'zh-TW':'zh-CN'
   if(Object.hasOwn(packs,locale.language))return locale.language as Lang
 }catch{}
 return 'en'
}
export async function systemLanguage(){
 const tag=await invoke<string|null>('display_language').catch(()=>null)
 return resolveLanguage(tag||navigator.language)
}
export function useLanguage(system:Lang){
 const [preference,setPreference]=useState(()=>localStorage.getItem('language')||'system')
 const choice=Object.hasOwn(packs,preference)?preference as Lang:'system'
 const lang=choice==='system'?system:choice
 const t=packs[lang]
 useLayoutEffect(()=>{
   document.documentElement.lang=lang
   document.documentElement.dir=lang==='ar'?'rtl':'ltr'
   void invoke('tray_labels',{show:t.open,quit:t.quit}).catch(()=>{})
 },[lang,t])
 function select(value:string){
   localStorage.setItem('language',value)
   setPreference(value)
 }
 return {lang,t,choice,select}
}
export type Locale=ReturnType<typeof useLanguage>
export function addressHint(lang:Lang,name:string,hint:string,hour:number){
 const t=packs[lang]
 const greeting=hour<5||hour>=22?t.night:hour<12?t.morning:hour<18?t.afternoon:t.evening
 if(lang==='ja')return (name?name+'さん、':'')+greeting+'。'+hint
 if(lang==='ko')return (name?name+'님, ':'')+greeting+'! '+hint
 if(lang==='zh-CN'||lang==='zh-TW')return (name?name+'，':'')+greeting+'！'+hint
 if(lang==='ar')return greeting+(name?' يا '+name:'')+'، '+hint
 const hello=greeting+(name?' '+name:'')
 if(lang==='tr')return hello+', '+hint.replace(/^./u,start=>start.toLocaleLowerCase(lang))
 return hello+'! '+hint
}
export function percent(lang:Lang,n:number){
 return new Intl.NumberFormat(lang,{style:'percent'}).format(n/100)
}
