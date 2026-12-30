import { type CSSProperties, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Brain, ArrowUp, ArrowLeft, Check, ChevronDown, Copy, ImagePlus, Keyboard, Moon, Palette, RotateCcw, Settings2, Square, Sun, X, Power, Blend, Gauge, Monitor, Plus, Search, AlertCircle } from 'lucide-react'
import Markdown from 'react-markdown'
import gfm from 'remark-gfm'
import '@fontsource-variable/manrope'
import codex from '@lobehub/icons-static-svg/icons/openai.svg'
import agy from '@lobehub/icons-static-svg/icons/gemini-color.svg'
import claude from '@lobehub/icons-static-svg/icons/claude-color.svg'
import './style.css'
import {QuotaRows,useQuotas} from './quotas'

import {automaticEffort,levels,useModels,type Provider,type Model} from './models'
type Panel = 'settings'|'provider'|'models'|'effort'|null
const names = {codex:'ChatGPT',agy:'Gemini',claude:'Claude'}
const tools = {codex:'Codex',agy:'Antigravity',claude:'Claude Code'}
const menuName = (id:Provider)=>names[id]+' ('+tools[id]+')'
function shortModelName(label:string){
 const name=label.replace(/^(?:GPT|Gemini|Claude)[ -]+/i,'').trim()
 return name.replace(/-/g,' ').replace(/\b[a-z]/g,c=>c.toUpperCase())||label
}
const fallbackKeys = ['Alt+Q','Ctrl+Space','Ctrl+Shift+Space','Alt+Space','Ctrl+Shift+Q','Alt+Z']
const pref = (k:string, fallback='')=> localStorage.getItem(k) || fallback
const save = (k:string,v:string)=> localStorage.setItem(k,v)
const keyLabel = (k:string)=>k.split('+').map(part=>{
 const labels:Record<string,string>={Super:'Win',Space:'Boşluk',ArrowUp:'↑',ArrowDown:'↓',ArrowLeft:'←',ArrowRight:'→'}
 return labels[part]??part.replace(/^(Key|Digit)/,'')
}).join(' + ')

function ShortcutRecorder({value,bind}:{value:string,bind:(key:string)=>Promise<void>}){
 const [recording,setRecording]=useState(false)
 const [saving,setSaving]=useState(false)
 const [preview,setPreview]=useState('')
 function cancel(){
   setRecording(false)
   setPreview('')
 }
 return <div className="setting shortcut">
   <Keyboard/>Kısayol
   {recording&&<small>Esc ile iptal et</small>}
   <button className="pill" aria-label="Pencere kısayolu" aria-pressed={recording} disabled={saving}
     data-tip={recording?'Kaydı iptal et':'Yeni kısayol için tıkla ve tuşlara bas'}
     onClick={()=>recording?cancel():setRecording(true)} onBlur={cancel}
     onKeyDown={e=>{
       if(!recording)return
       e.stopPropagation()
       if(e.key==='Tab'&&!e.ctrlKey&&!e.altKey&&!e.metaKey){cancel();return}
       e.preventDefault()
       if(e.repeat)return
       if(e.key==='Escape'){cancel();return}
       const mods=[e.ctrlKey&&'Ctrl',e.altKey&&'Alt',e.shiftKey&&'Shift',e.metaKey&&'Super'].filter(Boolean)
       if(['Control','Alt','Shift','Meta','AltGraph'].includes(e.key)){
         setPreview(keyLabel(mods.join('+'))+' + …')
         return
       }
       if(!e.ctrlKey&&!e.altKey&&!e.metaKey&&!/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)){
         setPreview('Ctrl, Alt veya Win ile dene')
         return
       }
       const key=[...mods,e.code.replace(/^Key(?=[A-Z]$)/,'')].join('+')
       cancel()
       setSaving(true)
       void bind(key).catch(()=>{}).finally(()=>setSaving(false))
     }}
     onKeyUp={e=>{
       if(recording&&!e.ctrlKey&&!e.altKey&&!e.shiftKey&&!e.metaKey&&['Control','Alt','Shift','Meta'].includes(e.key))setPreview('')
     }}>
     {saving?'Kaydediliyor…':recording?preview||'Tuşlara bas…':keyLabel(value)||'Kısayol seç'}
   </button>
 </div>
}
const freshId = ()=>crypto.getRandomValues(new Uint32Array(1))[0]
const brandIcons={codex,agy,claude}
function SymbolIcon({id}:{id:Provider}){
 return <img className="provider-icon" data-provider={id} alt="" src={brandIcons[id]} draggable={false}/>
}
function Tooltip(){
 const [target,setTarget]=useState<HTMLElement|null>(null)
 const tip=useRef<HTMLDivElement>(null)
 useEffect(()=>{
   let timer:number|undefined
   let active:HTMLElement|null=null
   function hide(){
     clearTimeout(timer)
     active=null
     setTarget(null)
   }
   function enter(event:Event){
     const el=event.target
     if(!(el instanceof Element))return
     if(event.type==='focusin'&&!el.matches(':focus-visible'))return
     const next=el.closest<HTMLElement>('[data-tip]')
     if(next===active)return
     hide()
     if(!next)return
     active=next
     timer=window.setTimeout(()=>{if(next.isConnected)setTarget(next)},320)
   }
   function leave(event:PointerEvent){
     if(event.relatedTarget instanceof Node && active?.contains(event.relatedTarget))return
     hide()
   }
   const controller=new AbortController()
   const {signal}=controller
   document.addEventListener('pointerover',enter,{signal})
   document.addEventListener('pointerout',leave,{signal})
   document.addEventListener('focusin',enter,{signal})
   document.addEventListener('focusout',hide,{signal})
   document.addEventListener('pointerdown',hide,{signal,capture:true})
   document.addEventListener('keydown',hide,{signal,capture:true})
   document.addEventListener('scroll',hide,{signal,capture:true})
   window.addEventListener('blur',hide,{signal})
   window.addEventListener('resize',hide,{signal})
   return ()=>{clearTimeout(timer);controller.abort()}
 },[])
 useLayoutEffect(()=>{
   const box=tip.current
   if(!target||!box)return
   if(!target.isConnected){setTarget(null);return}
   box.textContent=target.dataset.tip||''
   const rect=target.getBoundingClientRect()
   const x=rect.left+(rect.width-box.offsetWidth)/2
   const above=rect.top-box.offsetHeight-7
   box.style.left=Math.max(12,Math.min(x,innerWidth-box.offsetWidth-12))+'px'
   box.style.top=(above>=10?above:Math.min(rect.bottom+7,innerHeight-box.offsetHeight-10))+'px'
   target.setAttribute('aria-describedby','tooltip')
   return ()=>target.removeAttribute('aria-describedby')
 })
 return target?<div ref={tip} id="tooltip" role="tooltip"/>:null
}
function App(){
 const [provider,setProvider]=useState<Provider>(pref('provider','codex') as Provider)
 const [blocked,setBlocked]=useState<Provider[]>([])
 const [installed,setInstalled]=useState<Provider[]>([])
 const [model,setModel]=useState(pref(provider))

 const [query,setQuery]=useState('')
 const [panel,setPanel]=useState<Panel>(null)
 const [showQuotas,setShowQuotas]=useState(()=>pref('showQuotas','on')==='on')
 const quotas=useQuotas(installed,showQuotas&&panel==='provider')
 const {models,loading,defaults}=useModels(installed,provider,panel==='models'||panel==='provider'||panel==='effort')
 const defaultName=defaults[provider]
 const defaultInfo=defaultName??(defaultName===undefined?'Kontrol ediliyor…':'Model bilgisi alınamadı')
 const selected=models.find(m=>m.id===model||Object.values(m.variants).includes(model))
 const commonLevels=!model&&provider!=='agy'&&models.length
   ?models[0].levels.filter(k=>models.every(m=>m.levels.includes(k))):[]
 const choices=selected?.levels??commonLevels
 const variant=selected?.levels.find(k=>selected.variants[k]===model)
 const effortKey='effort:'+provider+':'+(selected?.id??model)
 const saved=pref(effortKey)
 const effort=variant||(choices.includes(saved)?saved:'')
 const autoLevel=automaticEffort(provider,models,model,defaultName)
 const autoLabel=autoLevel&&Object.hasOwn(levels,autoLevel)?levels[autoLevel]:null
 const automaticText=autoLabel?'Otomatik · '+autoLabel:'Otomatik'
 const [hotkey,setHotkey]=useState(pref('hotkey','Alt+Q'))
 const [systemLight,setSystemLight]=useState(()=>matchMedia('(prefers-color-scheme: light)').matches)
 useEffect(()=>{
   const media=matchMedia('(prefers-color-scheme: light)')
   const update=()=>setSystemLight(media.matches)
   media.addEventListener('change',update)
   update()
   return ()=>media.removeEventListener('change',update)
 },[])
 const [theme,setTheme]=useState(pref('theme','dark'))
 const [transparency,setTransparency]=useState(Number(pref('transparency','42')))
 const [transparent,setTransparent]=useState(pref('transparent',pref('frost','off'))==='on')
 const [startup,setStartup]=useState(false)
 const [text,setText]=useState('')
 const [answer,setAnswer]=useState('')
 const [busy,setBusy]=useState(false)
 const [copied,setCopied]=useState(false)
 const [error,setError]=useState('')
 const [image,setImage]=useState<string|null>(null)
 const input=useRef<HTMLTextAreaElement>(null)
 const card=useRef<HTMLDivElement>(null)
 const picker=useRef<HTMLInputElement>(null)
 const current=useRef<number|null>(null)
 const generation=useRef(0)
 const focus=()=>input.current?.focus()
 const stop=()=>{
    if(current.current!==null)void invoke('cancel',{id:current.current})
    current.current=null
    setBusy(false)
 }
 function reset(){
    stop();generation.current++;setText('');setAnswer('');setImage(null);setError('');setPanel(null);setCopied(false)
    requestAnimationFrame(focus)
 }
 function changeProvider(p:Provider){
    setProvider(p);save('provider',p);setModel(pref(p));setPanel(null);setError('');focus()
 }
 async function bind(key:string){
    try{await invoke('shortcut',{key});setHotkey(key);save('hotkey',key);setError('')}
    catch(e){setError(String(e));throw e}
 }
 useEffect(()=>{
    const handlers=[
        listen('clear',reset),
        listen('focus-input',()=>{
          card.current?.animate([{opacity:.55,transform:'translateY(-6px) scale(.99)'},{opacity:1,transform:'none'}],{duration:145,easing:'ease-out'})
          requestAnimationFrame(()=>{if(!document.querySelector('.search'))focus()})
        }),
        listen<number>('limit',e=>document.documentElement.style.setProperty('--screen',e.payload+'px'))
    ]
    const observer=new ResizeObserver(entries=>{
      const height=Math.ceil(entries[0].borderBoxSize[0].blockSize)
      void invoke('fit',{height})
    })
    observer.observe(card.current!)
    void (async()=>{
       await Promise.all(handlers)
       const {ready:found,blocked}=await invoke<{ready:Provider[],blocked:Provider[]}>('installed')
       setBlocked(blocked)
       setInstalled(found)
       if(blocked.includes(provider))setError(names[provider]+' için imza veya yayıncı doğrulanamadı. Resmî sürümü kur ya da başka bir hizmet seç.')
       else if(found.length && !found.includes(provider))changeProvider(found[0])
       else if(!found.length)setError('Codex, Antigravity veya Claude Code komut satırı aracını kurup oturum aç.')
       try{await invoke('shortcut',{key:hotkey})}
       catch{
         setHotkey('')
         for(const key of fallbackKeys.filter(k=>k!==hotkey)){
           try{await bind(key);setError('Eski kısayol kullanımda. Yeni kısayolun '+keyLabel(key)+'.');break}catch{}
         }
       }
       await invoke('ready')
       setStartup(await invoke<boolean>('startup').catch(()=>false))
    })().catch(e=>{setError(String(e));void invoke('ready')})
    return ()=>{observer.disconnect();handlers.forEach(async h=>(await h)())}
 },[])
 useLayoutEffect(()=>{
    const t=input.current
    if(t){t.style.height='0';t.style.height=Math.min(t.scrollHeight,126)+'px'}
 },[text,panel,busy,answer])
 useEffect(()=>{
   function handle(e:KeyboardEvent){
      if(e.key==='Escape'){
        e.preventDefault()
        if(panel){setPanel(null);requestAnimationFrame(focus)}
        else {stop();void invoke('hide')}
      }
      if(e.ctrlKey && e.key==='Enter' && answer && !busy){e.preventDefault();reset()}
   }
   window.addEventListener('keydown',handle)
   return()=>window.removeEventListener('keydown',handle)
 },[panel,answer,busy])
 function attach(file?:File){
   if(!file||busy||provider!=='codex')return
   if(!['image/png','image/jpeg'].includes(file.type)||file.size>8388608){setError('En fazla 8 MB boyutunda PNG veya JPG seç.');return}
   const id=++generation.current
   const reader=new FileReader()
   reader.onload=()=>{if(id===generation.current){setImage(String(reader.result));setError('');focus()}}
   reader.readAsDataURL(file)
 }
 async function send(){
    if(current.current!==null||(!text.trim()&&!image)||!installed.includes(provider))return
    const id=freshId()
    current.current=id
    setBusy(true);setPanel(null);setCopied(false);setAnswer('');setError('')
    const output=new Channel<string>()
    output.onmessage=s=>{if(current.current===id)setAnswer(s)}
    try{
      const result=await invoke<string>('ask',{req:{id,provider,model,effort:provider==='agy'?'':effort,prompt:text.trim()||'Bu görseli açıkla.',image:image?.split(',')[1]??null},output})
      if(current.current===id)setAnswer(result)
    }catch(e){if(current.current===id)setError(String(e))}
    finally{if(current.current===id){current.current=null;setBusy(false)}}
 }
 function toggle(p:Panel){
    setQuery('')
    if(panel===p){setPanel(null);requestAnimationFrame(focus)}
    else setPanel(p)
 }
 const search=query.trim().toLowerCase()
 const shown=models.filter(m=>[m.label,m.id,...Object.values(m.variants)].some(s=>s.toLowerCase().includes(search)))
 const defaultLabel=models.find(m=>m.id===defaultName||Object.values(m.variants).includes(defaultName||''))?.label||defaultName
 const modelName=model?shortModelName(selected?.label||model):defaultLabel?shortModelName(defaultLabel.replace(/\s*\((?:low|medium|high|xhigh|max|ultra|minimal|none|persistent)\)$/i,'')):'Varsayılan'
 const result=!!answer||busy
 function choose(id:string){
   save(provider,id);setModel(id);setPanel(null);setError('');requestAnimationFrame(focus)
 }
 function chooseModel(m:Model){
   const ids=Object.values(m.variants)
   const remembered=pref('effort:'+provider+':'+m.id)
   choose(ids.find(id=>id===search)||ids.find(id=>id===model)||m.variants[remembered]||m.variants.medium||ids[0]||m.id)
 }
 function chooseEffort(level:string){
   save(effortKey,level)
   choose(selected?.variants[level]||model)
 }
 return <div ref={card} className={'card '+(theme==='system'?(systemLight?'light':'dark'):theme)}
   style={{'--opacity':transparent?1-transparency/100:1} as CSSProperties}>
   <header onMouseDown={e=>{if(e.button===0&&!(e.target as Element).closest('button'))void getCurrentWindow().startDragging()}}>
      <button className={'icon '+(panel==='settings'?'selected':'')} data-tip={panel==='settings'?'Ayarları kapat':'Ayarları aç'} aria-label="Ayarlar" onClick={()=>toggle('settings')}><Settings2/></button>
   </header>
   {panel==='settings'?<section className="settings">
     <button className="back" data-tip="Geri dön · Esc" onClick={()=>toggle('settings')}><ArrowLeft/> Ayarlar</button>
     <ShortcutRecorder value={hotkey} bind={bind}/>
     <div className="setting" role="group" aria-label="Görünüm">
       <Palette/>Görünüm
       <div className="themes">
         {([['dark','Koyu',Moon],['light','Açık',Sun],['system','Sistem',Monitor]] as const).map(([id,name,Icon])=>
           <button key={id} data-tip={id==='system'?'Windows temasını takip et':name+' temayı kullan'} aria-pressed={theme===id} onClick={()=>{save('theme',id);setTheme(id)}}><Icon/>{name}</button>)}
       </div>
     </div>
     <div className="setting">
       <Blend/>Saydamlık
       <input aria-label="Saydamlık düzeyi" type="range" min="10" max="75" step="1" disabled={!transparent}
         style={{'--fill':(transparency-10)/65*100+'%'} as CSSProperties}
         value={transparency} aria-valuetext={'%'+transparency}
         onChange={e=>{setTransparency(+e.target.value);save('transparency',e.target.value)}}/>
       <output>%{transparent?transparency:0}</output>
       <button className="switch" data-tip={transparent?'Saydamlığı kapat':'Saydamlığı aç'} aria-label="Saydamlık" role="switch" aria-checked={transparent} onClick={()=>{
         save('transparent',transparent?'off':'on');setTransparent(!transparent)
       }}><span/></button>
     </div>
     <label><Gauge/>Kullanım limitlerini göster<button className="switch" role="switch" aria-label="Kullanım limitlerini göster" aria-checked={showQuotas}
       data-tip={showQuotas?'Limitleri gizle ve kota sorgularını durdur':'Hizmet menüsünde kalan kotayı göster'}
       onClick={()=>{save('showQuotas',showQuotas?'off':'on');setShowQuotas(!showQuotas)}}><span/></button></label>
     <label><Power/>Windows açıldığında başlat<button data-tip={startup?'Otomatik başlatmayı kapat':'Windows ile birlikte başlat'} aria-label="Otomatik başlat"  role="switch" aria-checked={startup} className="switch" onClick={()=>void invoke<boolean>('startup',{enabled:!startup}).then(setStartup).catch(e=>setError(String(e)))}><span/></button></label>
     <p className="usage"><strong>Hesap ve kullanım</strong> Soruların seçtiğin hizmete gönderilir. Kendi hesabının kotası kullanılır. API veya ek kullanım ücrete tabi olabilir. {showQuotas?'Hizmet menüsünde kalan kotanı ve yenilenme saatini görebilirsin. Veriler beş dakika bellekte tutulur.':'Limitler gizliyken yeni kota sorgusu yapılmaz.'}</p>
     <p>Pırıltı bağımsız bir uygulamadır. OpenAI, Google veya Anthropic tarafından geliştirilmemiştir ve bu şirketlerin resmî onayını taşımaz.</p>
     <p>Enter ile gönder, Shift + Enter ile satır ekle. Esc ile kapatınca soru ve yanıt temizlenir. Seçtiğin hizmet kendi geçmişini tutabilir.</p>
   </section>:<>
    <div className="compose" onClick={()=>{setPanel(null);focus()}}>
      {image&&<div className="preview"><img src={image} alt="Eklenen görsel"/>{!result&&<button className="icon" aria-label="Görseli kaldır" data-tip="Görseli kaldır" onClick={()=>setImage(null)}><X/></button>}</div>}
      <textarea autoFocus spellCheck={false} aria-label="Sorun" rows={1} ref={input} placeholder={image?'Bu görselle ilgili bir şey sor…':'Aklında ne var?'} value={text} readOnly={result} maxLength={22000}
       onChange={e=>setText(e.target.value)}
       onPaste={e=>{const f=e.clipboardData.files[0];if(f&&!result){e.preventDefault();if(provider!=='codex')setError('Görsel eklemek için '+names.codex+' seç.');else attach(f)}}}
       onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing&&!result){e.preventDefault();void send()}}}/>
    </div>
    {result&&<section className="response">
      {answer?<article><Markdown remarkPlugins={[gfm]} skipHtml components={{a:({children,href})=><span title={href}>{children} {href&&<code>{href}</code>}</span>,img:({alt})=><span>{alt}</span>}}>{answer}</Markdown></article>:<div className="waiting" role="status">Düşünüyor…</div>}
    </section>}
    <footer>
     {!result&&provider==='codex'&&<>
       <input ref={picker} type="file" hidden accept="image/png,image/jpeg" onChange={e=>{attach(e.target.files?.[0]);e.target.value=''}}/>
       <button className="icon add" data-tip="Görsel ekle veya yapıştır · Ctrl + V" aria-label="Görsel ekle" onClick={()=>picker.current?.click()}><ImagePlus/></button><div className="divider"/>
     </>}
     <button data-tip={result?'Hizmeti yeni soruda değiştirebilirsin':image?'Hizmeti değiştirmek için görseli kaldır':'Yapay zekâ hizmetini seç'} className={'provider '+(panel==='provider'?'selected':'')} disabled={result||!!image} onClick={()=>toggle('provider')}><SymbolIcon id={provider}/>{names[provider]}{!result&&!image&&<ChevronDown className="caret"/>}</button>
     {!result&&<button className={'model '+(panel==='models'?'selected':'')} onClick={()=>toggle('models')} data-tip={!model&&defaultName?'Varsayılan · '+defaultName:'Model seç'}><span>{modelName}</span><ChevronDown className="caret"/></button>}
     {!result&&<button className={'effort '+(panel==='effort'?'selected':'')} aria-label="Düşünme düzeyi"
       disabled={!choices.length} data-tip={choices.length?'Düşünme düzeyini seç':autoLabel?'Varsayılan düşünme düzeyi · '+autoLabel:!model?'Önce bir model seç':'Bu modelde düşünme düzeyi seçilemiyor'}
       onClick={()=>toggle('effort')}><Brain/>{levels[effort]||automaticText}<ChevronDown className="caret"/></button>}
     <div className="space"/>
     {busy?<button className="pill" data-tip="Yanıtı durdur" onClick={stop}><Square fill="currentColor" size={12}/>Durdur</button>:answer?<>
       <button className="icon" aria-label="Yeniden yanıtla" data-tip="Yeniden yanıtla" onClick={()=>void send()}><RotateCcw/></button>
       <button className="pill" data-tip="Yanıtı panoya kopyala" onClick={async()=>{try{await navigator.clipboard.writeText(answer);setCopied(true);setTimeout(()=>setCopied(false),1800)}catch{setError('Kopyalanamadı. Metni seçip Ctrl + C kullanabilirsin.')}}}>{copied?<Check/>:<Copy/>}{copied?'Kopyalandı':'Kopyala'}</button>
       <button className="send new" data-tip="Yeni soru sor · Ctrl + Enter" onClick={reset}><Plus/>Yeni soru</button>
     </>:<button className="send" aria-label="Gönder" data-tip={!installed.includes(provider)?'Önce kurulu bir hizmet seç':!text.trim()&&!image?'Göndermek için bir soru yaz':'Gönder · Enter'} disabled={(!text.trim()&&!image)||!installed.includes(provider)} onClick={()=>void send()}><ArrowUp size={21} strokeWidth={2.4}/></button>}
    </footer>
    {panel==='provider'&&<section className="menu">
      {(Object.keys(names) as Provider[]).map(p=><div className="service" key={p}><button data-tip={menuName(p)+(installed.includes(p)?' ile devam et':blocked.includes(p)?' imzası doğrulanamadı. Resmî sürümü kur.':' kurulu değil')} disabled={!installed.includes(p)} onClick={()=>changeProvider(p)}><SymbolIcon id={p}/>{menuName(p)}<div className="space"/>{installed.includes(p)&&defaults[p]&&<small className="default-info">Varsayılan · {defaults[p]}</small>}{!installed.includes(p)?<small>{blocked.includes(p)?'İmza doğrulanamadı':'Kurulu değil'}</small>:p===provider&&<Check/>}</button>
        {showQuotas&&installed.includes(p)&&<QuotaRows entry={quotas[p]}/>}</div>)}
      <p className="usage">Her soru kendi hesabının kotasını kullanır. API veya ek kullanım ücrete tabi olabilir. Claude Code’a kendi hesabınla giriş yap.</p>
    </section>}
    {panel==='effort'&&<section className="menu reasoning">
      <div className="list">
        {(variant?choices:['',...choices]).map(level=>
          <button key={level} data-tip={level?'Düşünme düzeyi · '+levels[level]:'Modelin varsayılan düzeyini kullan'} onClick={()=>chooseEffort(level)}>
            {levels[level]||'Otomatik'}{!level&&<small className="default-info">{autoLabel||'Düzey bilinmiyor'}</small>}<div className="space"/>{level===effort&&<Check/>}
          </button>)}
      </div>
    </section>}
    {panel==='models'&&<section className="menu">
      <div className="search"><Search/><input autoFocus value={query} placeholder="Model ara veya model kimliğini yaz" onChange={e=>setQuery(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'&&search){if(shown.length)chooseModel(shown[0]);else choose(query.trim())}}}/></div>
      <div className="list">
      {!query&&<button data-tip="Hizmetin varsayılan modelini kullan" onClick={()=>choose('')}>Varsayılan <small className="default-info">{defaultInfo}</small><div className="space"/>{!model&&<Check/>}</button>}
      {shown.map(m=><button data-tip={m.label+' modelini kullan'} key={m.id} onClick={()=>chooseModel(m)}>{m.label}<div className="space"/>{selected===m&&<Check/>}</button>)}
      {!shown.length&&query.trim()&&<button data-tip="Yazdığın model kimliğini kullan" onClick={()=>choose(query.trim())}>Kullan · {query.trim()}</button>}
      {loading&&<p>Modeller yükleniyor…</p>}
      </div>
    </section>}
   </>}
   <Tooltip/>
   {error&&<aside role="alert"><AlertCircle/>{error}<button className="icon" aria-label="Uyarıyı kapat" data-tip="Uyarıyı kapat" onClick={()=>setError('')}><X/></button></aside>}
 </div>
}
createRoot(document.getElementById('root')!).render(<App/>)
