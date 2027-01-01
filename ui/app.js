'use strict'
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)]
const root=$('#app'),audio=$('#audio'),INAUDIBLE='[inaudible]'
const ICON={
 back:'<path d="M15 5l-7 7 7 7"/>',down:'<path d="M6 9l6 6 6-6"/>',undo:'<path d="M4 10h10a5 5 0 010 10h-3M8 5l-5 5 5 5"/>',redo:'<path d="M20 10H10a5 5 0 000 10h3M16 5l5 5-5 5"/>',
 find:'<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>',more:'<circle cx="5" cy="12" r=".8"/><circle cx="12" cy="12" r=".8"/><circle cx="19" cy="12" r=".8"/>',gear:'<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
 play:'<path d="M7 4.5v15l12-7.5z"/>',pause:'<path d="M7 5h3.6v14H7zM13.4 5H17v14h-3.6z"/>',b3:'<path d="M4 5v5h5M4.5 10a8 8 0 112 8"/>',f3:'<path d="M20 5v5h-5M19.5 10a8 8 0 10-2 8"/>',ok:'<path d="M5 12.5l4.5 4.5L19 7.5"/>',x:'<path d="M6 6l12 12M18 6L6 18"/>',bin:'<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>',ear:'<path d="M4 9v6h4l5 4V5L8 9zM16.5 9a4 4 0 010 6M19 6.5a8 8 0 010 11"/>'}
const ico=n=>{const t=document.createElement('template');t.innerHTML=`<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[n]}</svg>`;return t.content.firstChild}
// h('button.main',{onclick},'text',node) builds elements; text is never parsed as HTML.
function h(tag,...kids){const[n,...c]=tag.split('.'),e=document.createElement(n||'div');if(c.length)e.className=c.join(' ')
 if(kids[0]&&typeof kids[0]=='object'&&!kids[0].nodeType&&!Array.isArray(kids[0]))for(const[k,v]of Object.entries(kids.shift())){if(v==null||v===false)continue;if(k.startsWith('on'))e[k]=v;else if(k=='style')e.style.cssText=v;else if(k in e&&!k.startsWith('aria')&&typeof v!='string')e[k]=v;else e.setAttribute(k,v===true?'':v)}
 for(const k of kids.flat(9))if(k!=null&&k!==false)e.append(k);return e}
async function api(what,body={}){let r;try{r=await(await fetch('/api/'+what,{method:'POST',body:JSON.stringify(body)})).json()}catch{throw Error('Verbatim could not finish that. Try again.')}if(r&&r.error)throw Error(r.error);return r}
const clock=ms=>{const s=Math.max(0,Math.floor(ms/1000)),p=n=>String(n).padStart(2,'0');return s>=3600?`${Math.floor(s/3600)}:${p(Math.floor(s/60)%60)}:${p(s%60)}`:`${Math.floor(s/60)}:${p(s%60)}`}
const count=(n,one,many=one+'s')=>`${n} ${n==1?one:many}`
let S={},people=0,lang='en'

function toast(msg,label,fn){const t=$('#toast');clearTimeout(t.k);t.replaceChildren(h('div',msg,label&&h('button',{onclick(){t.replaceChildren();fn()}},label)));t.k=setTimeout(()=>t.replaceChildren(),label?7000:3200)}
const fill=(d,...kids)=>d.replaceChildren(...kids.flat(9).filter(k=>k!=null&&k!==false))
function box(cls,...kids){const d=h('dialog'+cls,...kids);document.body.append(d);d.onclose=()=>d.remove();d.onclick=e=>{if(e.target==d)d.close()};d.showModal();return d}
function fail(e,title='That did not work'){const m=String(e.message||e);box('.small',h('h2',title),h('p',m),h('.end',h('button.main',{autofocus:true,onclick(e){e.target.closest('dialog').close()}},'Close')))}
function confirmBox(title,text,yes){return new Promise(r=>{let v=false;const d=box('.small',h('h2',title),h('p',text),h('.end',h('button.line',{onclick:()=>d.close()},'Cancel'),h('button.main',{onclick(){v=true;d.close()}},yes)));d.addEventListener('close',()=>r(v))})}
function menu(at,items){closeMenu();const m=h('.menu',{role:'menu'},items);document.body.append(m);const r=at.getBoundingClientRect?at.getBoundingClientRect():at,w=m.offsetWidth,H=m.offsetHeight
 m.style.left=Math.max(8,Math.min(innerWidth-w-8,r.left))+'px';m.style.top=(r.bottom+6+H>innerHeight-8?Math.max(8,r.top-H-6):r.bottom+6)+'px'
 menu.back=document.activeElement;$('button',m)?.focus();return m}
function closeMenu(){const m=$('.menu');if(m){m.remove();return true}}
addEventListener('mousedown',e=>{if(!e.target.closest('.menu'))closeMenu()},true)
function theme(){const t=S.settings?.theme||'system';document.documentElement.dataset.theme=t=='system'?(matchMedia('(prefers-color-scheme:dark)').matches?'dark':'light'):t;V.draw?.()}
matchMedia('(prefers-color-scheme:dark)').addEventListener('change',()=>theme())

/* ---------- Home ---------- */
const LANGS=[['en','English'],['ml','Malayalam'],['hi','Hindi'],['ta','Tamil'],['kn','Kannada'],['ar','Arabic'],['es','Spanish'],['fr','French'],['de','German'],['it','Italian'],['pt','Portuguese'],['zh','Chinese'],['ja','Japanese'],['ko','Korean'],['auto','Detect it for me']]
function seg(opts,val,set,label){const g=h('.seg',{role:'radiogroup','aria-label':label});for(const[v,t]of opts)g.append(h('button',{role:'radio','aria-checked':String(v==val),onclick(){$$('button',g).forEach(b=>b.setAttribute('aria-checked',String(b==this)));set(v)}},t));return g}
function lanes(){ // the same picture the timeline draws: two voices taking turns
 let s='';const turns=[[0,15,0],[17,24,1],[26,44,0],[45,49,1],[52,70,1],[72,80,0],[79,86,1],[88,100,0]];let r=7
 for(const[a,b,k]of turns)for(let x=a;x<b;x+=1.05){r=(r*73+41)%101;const H=4+r/101*22;s+=`<rect x="${x}%" y="${34+k*38-H/2}%" width=".55%" height="${H}%" rx="2" fill="var(--s${k})" opacity=".9"/>`}
 const t=document.createElement('template');t.innerHTML=`<svg class="lanes" aria-hidden="true" style="stroke:none">${s}</svg>`;return t.content.firstChild}
async function home(){leave();S=await api('state');lang=S.settings.language;theme()
 if(S.models.some(m=>m.required&&m.state!='ready'))return setup()
 const choose=async e=>{e?.stopPropagation();const r=await api('pick').catch(fail);if(r?.path)begin(r.path)}
 const list=S.recent.map(m=>h('.item',h('button.go',{onclick:()=>open(m.id)},h('b.cut',m.name),h('small',`${m.word?'Checked transcript, ':''}${clock(m.ms)}, ${count(m.speakers,'speaker')}`),m.review?[' ',h('span.due',`${m.review} to check`)]:''),
  h('button.bare.icon',{'aria-label':'Delete transcript of '+m.name,title:'Delete transcript',async onclick(){if(await confirmBox('Delete this transcript?',`“${m.name}” and your edits to it will be deleted. The recording itself is not touched.`,'Delete')){await api('delete',{id:m.id}).catch(fail);home()}}},ico('bin'))))
 root.replaceChildren(h('main.home',h('header.bar',h('.brand',h('i',h('b')),'Verbatim'),h('button.bare',{onclick:settings},ico('gear'),'Settings')),
  h('.desk',h('section.start',h('.zone',{onclick:choose},lanes(),h('h1','Drop a recording or a video'),h('p','You get the words, who said them and when. Nothing leaves this computer.'),h('button.main',{onclick:choose},'Choose a file')),
   h('.ask',h('div',h('.lab','How many people speak?'),seg([[0,'Not sure'],...[1,2,3,4,5,6].map(n=>[n,n])],people,v=>people=v,'How many people speak?')),
    h('div',h('label',{for:'lang'},'Language'),h('select#lang'.replace('#lang',''),{id:'lang',onchange(){lang=S.settings.language=this.value;api('settings',S.settings)}},LANGS.map(([v,t])=>h('option',{value:v,selected:v==lang},t))))),
   h('.second',h('div',h('b','Already have a transcript?'),h('small','Check it against the recording and save it as a Word file.')),h('button.line',{onclick:()=>proofBox()},'Check a transcript')),h('.later')),
   h('section.past',h('h2','Your transcripts'),h('.list',list.length?list:h('p.soft',{style:'padding:0 12px'},'Finished transcripts are kept here. To see how it works first, ',h('button',{style:'all:unset;cursor:pointer;text-decoration:underline;color:var(--ink)',onclick:()=>begin(null)},'try the practice conversation'),'.'))))));later()}
// Optional files may still be on their way after the first page opens.
function later(){clearInterval(watch);const draw=()=>{const b=$('.home .later');if(!b)return clearInterval(watch);const f=S.fetch;fill(b,f.running||f.problem?h('.hint',h('b',f.running?'Getting the optional files':'The optional files are not complete'),fetchBar(draw)):null);if(!f.running&&!f.problem)clearInterval(watch)};draw();if(S.fetch.running||S.fetch.problem)watchFiles(draw)}
async function begin(path,again){try{const r=path?await api('start',{path,speakers:people,language:lang,again}):await api('sample')
  if(r.open)return open(r.open);if(r.setup)return setup();working()}catch(e){fail(e,'This recording could not be started')}}
window.dragging=on=>{$('#drop').hidden=!on||!!$('.work,dialog')}
window.dropped=p=>{$('#drop').hidden=true;if($('.work')||!p.length)return;if($('dialog'))return;save.now();const text=p.find(x=>/\.(docx?|txt)$/i.test(x));if(text)return proofBox({word:text,path:p.find(x=>x!=text)});begin(p[0]);if(p.length>1)toast('One recording at a time. Starting with the first.')}

/* ---------- First run and settings ---------- */
const gb=b=>b>=1e9?(b/1e9).toFixed(1)+' GB':Math.max(1,Math.round(b/1e6))+' MB'
const missing=(need)=>S.models.filter(m=>m.state!='ready'&&(!need||m.required))
function fileRow(m){const f=S.fetch||{},on=f.running&&f.key==m.key&&m.state!='checking',b=m.state=='ready'?h('.ready',ico('ok'),'Ready'):m.state=='checking'||m.state=='found'?h('span.soft','Checking the file…'):on?h('span.num',`${Math.floor(f.done/f.total*100)}%`):h('span.soft',f.running?'Waiting':'Not downloaded')
 return h('.set',h('div',h('b',m.title,m.required?'':' (optional)'),h('small',m.state=='bad'?'The file is damaged. Download it again.':`${m.about} ${m.size}`),on?h('i.meter',{style:`--p:${f.done/f.total*100}%`}):null),b)}
// What is being downloaded, how much is left, and for how long.
function fetchBar(redraw){const f=S.fetch||{},miss=missing(),go=all=>async()=>{await api('fetch',{all}).catch(fail);S=await api('state');redraw()}
 if(f.running){const left=f.total-f.done+f.rest,s=f.speed>2e4?left/f.speed:0;return h('.fetch',h('p',f.key?`${gb(left)} left${s?', '+deep.left(s):''}`:'Looking for files that are already here…',f.speed>2e4?h('span.soft',`  ${gb(f.speed)} per second`):null),h('button.line',{async onclick(){this.disabled=true;await api('fetch-stop').catch(fail);setTimeout(async()=>{S=await api('state');redraw()},700)}},'Pause'))}
 if(!miss.length)return null;const some=missing(true),sum=l=>gb(l.reduce((a,m)=>a+m.bytes,0))
 return h('.fetch',h('p',f.problem||'They come from huggingface.co. This is the only time Verbatim uses the internet.'),h('div.two',some.length&&some.length<miss.length?h('button.line',{onclick:go(false)},`Only the needed ones (${sum(some)})`):null,h('button.main',{onclick:go(true)},`${f.problem?'Try again':'Download'} (${sum(miss)})`)))}
let watch
function watchFiles(redraw){clearInterval(watch);watch=setInterval(async()=>{const s=await api('state').catch(()=>null);if(!s)return
 if(s.models.some(m=>m.state=='found')&&!s.fetch.running&&!watch.busy){watch.busy=1;api('collect').finally(()=>watch.busy=0)}
 const k=x=>JSON.stringify([x.models,x.gpu,!!x.deep_blocked,x.fetch]);if(k(s)!=k(S)){S=s;redraw()}},1000)}
function setup(){const draw=()=>{const go=!missing(true).length
  root.replaceChildren(h('main.setup',h('div',h('h1',go&&!missing().length?'Ready':'Getting the speech files'),h('p.soft',{style:'max-width:60ch'},'Verbatim needs these files once. After that it works without the internet, and your recordings never leave this computer.'),h('.slot'),S.models.map(fileRow),h('.end',{style:'display:flex;justify-content:flex-end;align-items:center;gap:14px;margin-top:22px'},go&&missing().length?h('span.soft','The optional files carry on in the background.'):null,h('button.main',{disabled:!go,onclick(){clearInterval(watch);home()}},'Start')))));const b=fetchBar(draw);if(b)$('.slot').replaceWith(b)}
 draw();watchFiles(draw);if(S.first&&!setup.once&&!S.fetch.running){setup.once=1;api('fetch',{all:true}).catch(fail)}}
function settings(){const s=S.settings,put=()=>api('settings',s).catch(fail);const d=box('',h('div'))
 const draw=()=>{const y=d.scrollTop;fill(d,h('h2','Settings'),
  h('.set',h('div',h('b','Second listen'),h('small','Reads everything twice and marks words that change, and listens again where a voice was heard but nothing was written. Takes longer.')),h('input',{type:'checkbox','aria-label':'Second listen',checked:s.check,onchange(){s.check=this.checked;put()}})),
  h('.set'+(S.deep_blocked?'.off':''),h('div',h('b','Deep check for people talking at once'),h('small',S.deep_blocked||'Runs after each transcript and listens again where voices overlap. On the processor this can take longer than the recording itself.')),(g=>{if(S.deep_blocked)$$('button',g).slice(1).forEach(b=>b.disabled=true);return g})(seg([['off','Off'],['overlaps','Overlaps only'],['all','Whole recording']],s.deep,v=>{s.deep=v;put()},'Deep check'))),
  S.deep_gpu_here&&h('label.set'+(S.deep_blocked||s.deep=='off'?'.off':''),h('div',h('b','Run the deep check on the graphics card'),h('small','Much faster. Needs a separate card with 3 GB free. If the card is full or fails, the processor carries on.')),h('input',{type:'checkbox',checked:s.deep_gpu,onchange(){s.deep_gpu=this.checked;put()}})),
  h('.set',h('div',h('b','Use the graphics card'),h('small',S.gpu=='ready'?'Faster, with a separate card such as NVIDIA. Turn it off if transcribing fails.':S.gpu=='found'?'The package is in Downloads, ready to install.':'Optional, for speed. On the page that opens, pick the file with “vulkan” and “win_amd64.whl” in its name.')),S.gpu=='ready'?h('input',{type:'checkbox','aria-label':'Use the graphics card',checked:s.gpu,onchange(){s.gpu=this.checked;put()}}):S.gpu=='found'?h('button.line',{async onclick(){this.disabled=true;try{S=await api('install-gpu');draw();toast('Graphics card engine installed')}catch(e){fail(e);this.disabled=false}}},'Install'):h('button.line',{onclick:()=>api('get-model',{id:'gpu'})},'Open page')),
  h('label.set',h('div',h('b','UK spelling'),h('small','Colour, centre, realise. Names keep their spelling.')),h('input',{type:'checkbox',checked:s.uk,onchange(){s.uk=this.checked;put()}})),
  h('.set',h('div',h('b','Appearance')),seg([['system','Match Windows'],['light','Light'],['dark','Dark']],s.theme,v=>{s.theme=v;put();theme()},'Appearance')),
  h('h2',{style:'margin-top:22px;font-size:18px'},'Speech files'),fetchBar(draw),
  ...S.models.map(fileRow),
  h('p',{style:'margin-top:18px;font-size:14px'},'Recordings are never uploaded. The internet is used only to download the speech files above. Transcripts are saved on this computer, locked to your Windows account. Speech models: Cohere Transcribe 2, NVIDIA Nemotron 3, OpenAI Whisper, WeSpeaker, and DiCoW by BUT Speech@FIT (CC BY 4.0, converted by Synapsr).'),
  h('.end',h('button.main',{onclick:()=>d.close()},'Done')));d.scrollTop=y}
 draw();watchFiles(()=>d.isConnected&&draw())}

/* ---------- Working ---------- */
const STEPS={sound:'Reading the sound',words:'Writing the words',speakers:'Telling the voices apart',check:'Listening again to unclear moments',voices:'Comparing the voices',match:'Comparing with the transcript',second:'Listening again where they differ'}
let poll
function working(){clearInterval(poll);const ol=h('ol.steps'),live=h('.live',{tabindex:'0','aria-label':'Transcript so far'},h('p.soft','The words appear here as they are written.')),title=h('h1.name'),lead=h('p.soft')
 root.replaceChildren(h('main.work',h('section',title,lead,ol,h('button.line',{onclick(){this.disabled=true;this.textContent='Stopping…';api('cancel')}},'Cancel')),live))
 let n=0,seen=['sound']
 const tick=async()=>{const j=await api('job').catch(()=>null);if(!j||!$('.work'))return
  title.textContent=j.name;lead.textContent=j.kind=='speakers'?'Working out who said what. Your words stay as they are.':'You can use other programs while this runs.'
  const order=j.kind=='speakers'?['sound','speakers']:j.kind=='proof'?[...seen.filter(x=>x!='match'&&x!='second'),...(j.stage=='match'||j.stage=='second'?[]:[j.stage].filter(x=>!seen.includes(x))),'match','second']:['sound','words','speakers'];if(!seen.includes(j.stage))seen.push(j.stage);for(const s of seen)if(!order.includes(s))order.push(s)
  const at=order.indexOf(j.stage);ol.replaceChildren(...order.map((s,i)=>h('li'+(i<at?'.ok':i==at?'.on':''),i<at?ico('ok'):h('span.dot'),STEPS[s],h('span.num',i==at&&j.p>0?Math.round(j.p*100)+'%':''))))
  if(j.text.length<n){n=0;live.replaceChildren()}
  if(j.text.length>n){if(!n)live.replaceChildren();const end=live.scrollHeight-live.scrollTop-live.clientHeight<80;for(const t of j.text.slice(n))if(t.text)live.append(h('p',t.text));n=j.text.length;if(end)live.scrollTop=1e9}
  if(j.kind=='speakers'&&!n&&!live.dataset.k){live.dataset.k=1;live.replaceChildren(h('p.soft','Your transcript opens again when this finishes.'))}
  if(j.state!='running'){clearInterval(poll);if(j.state=='done')return open(j.id,true);if(j.kind=='speakers')await open(j.id);else await home();if(j.state=='error')fail(j.problem,j.kind=='speakers'?'The speakers could not be checked':j.kind=='proof'?'The transcript could not be checked':'This recording could not be transcribed')}}
 poll=setInterval(tick,350);tick()}

/* ---------- Review ---------- */
const V={doc:null}
let D,undo=[],redo=[],els=new Map,focusRow=null,stopAt=null,peaks=null,cur=-1,curW=-1
const WHY={ask:'The transcript and the recording differ here.',new:'This is on the recording but not in the transcript.',deep:'Found by the deep check, where people talk at the same time. Listen and confirm.',gap:'A voice is heard here, but the words are unclear. Listen and type what you hear.',recovered:'Added by the second listen. Check the words are really there.',overlap:'People talk over each other here. Check the words and the speaker.',speaker:'It is not certain who says this. Check the speaker.',words:'The underlined words are uncertain. Listen and correct them.'}
const due=r=>!r.done&&r.flags.length>0
const col=i=>`--c:var(--s${((i%8)+8)%8})`
const nameOf=i=>D.speakers[i]?.name||'Unknown'
function leave(){fixes.on=null;clearInterval(deep.k);film.close();$('.pill')?.remove();$('#toast').replaceChildren();clearInterval(poll);clearInterval(watch);save.now();audio.pause();audio.removeAttribute('src');audio.load();D=V.doc=null;V.draw=null;closeMenu()}
async function open(id,fresh){try{leave();S=await api('state');const d=await api('open',{id});D=V.doc=d;undo=[];redo=[];peaks=null;focusRow=stopAt=wanted=null;cur=curW=-1;number();draw();deep.watch()
  if(fresh&&d.notes.length)toast(d.notes[0].split('\n')[0])
  const s=await api('sound',{id});if(D!=d)return;peaks=s.peaks;if(s.video)film.open(id);audio.src='/sound/'+id;$('.play').disabled=false;V.draw();if(D.fresh&&nameless())whoIs();if(wanted){const[a,b]=wanted;wanted=null;playFrom(a);stopAt=b??null}
 }catch(e){if(D){$$('.ctl button').forEach(b=>b.disabled=true);fail(e,'The recording cannot be played')}else{await home();fail(e)}}}
const save=()=>{clearTimeout(save.t);const d=D;save.p=d;mark('Saving…');save.t=setTimeout(()=>save.now(),500)}
save.now=()=>{clearTimeout(save.t);const d=save.p;save.p=null;if(!d)return Promise.resolve();return api('save',{doc:d}).then(()=>mark('Saved'),e=>{mark('Not saved');fail(e,'Your changes are not saved')})}
addEventListener('pagehide',()=>save.now())
const mark=t=>{const e=$('.saved');if(e)e.textContent=t}
const snap=()=>JSON.stringify({speakers:D.speakers,rows:D.rows,name:D.name})
function change(fn){undo.push(snap());if(undo.length>60)undo.shift();redo=[];fn();draw(true);save()}
function step(from,to){if(!from.length)return;to.push(snap());Object.assign(D,JSON.parse(from.pop()));draw(true);save()}
const nextId=()=>1+Math.max(0,...D.rows.map(r=>r.id))

function draw(keep){const y=keep&&$('.sheet')?.scrollTop
 if(!keep||!$('.review')){
  root.replaceChildren(h('main.review',h('header.top',h('button.bare',{onclick:home},ico('back'),'All transcripts'),h('input.title',{type:'text','aria-label':'Transcript name',value:D.name,spellcheck:'false',onchange(){const v=this.value.trim();if(v)change(()=>D.name=v);else this.value=D.name}}),h('span.soft.saved',{style:'font-size:14px;margin:0 6px'},'Saved'),
    h('button.bare.icon.un',{'aria-label':'Undo',title:'Undo (Ctrl+Z)',onclick:()=>step(undo,redo)},ico('undo')),h('button.bare.icon.re',{'aria-label':'Redo',title:'Redo (Ctrl+Y)',onclick:()=>step(redo,undo)},ico('redo')),h('button.bare.icon',{'aria-label':'Find and replace',title:'Find and replace (Ctrl+F)',onclick:find},ico('find')),h('button.bare.icon',{'aria-label':'More',title:'More',onclick(){moreMenu(this)}},ico('more')),D.word?h('button.main',{onclick:saveWord},'Save Word file'):h('button.main',{onclick(){exportMenu(this)}},'Export',ico('down'))),
   h('.mid',h('.sheet',h('.rows')),h('aside.col',h('.film',{hidden:true}),h('.hint.deep',{hidden:true,role:'status'}),h('.side'))),
   h('footer.player',h('.ctl',h('button.bare.icon',{'aria-label':'Back 3 seconds',title:'Back 3 seconds (Alt+Left)',onclick:()=>skip(-3)},ico('b3')),h('button.main.play',{'aria-label':'Play',title:'Play or pause (Ctrl+Space)',disabled:!audio.src,onclick:toggle},ico('play')),h('button.bare.icon',{'aria-label':'Forward 3 seconds',title:'Forward 3 seconds (Alt+Right)',onclick:()=>skip(3)},ico('f3')),h('span.clock.num')),
    h('.ribbon',{role:'slider',tabindex:'0','aria-label':'Position in the recording','aria-valuemin':'0','aria-valuemax':String(Math.round(D.ms/1000))},h('canvas'),h('.tip.num',{hidden:true})),
    h('.right',h('button.bare.boost',{'aria-pressed':String(!!boost.on),title:'Make quiet voices louder while you listen',onclick:boost},ico('ear'),'Boost'),h('label.rate',h('span.soft','Speed '),h('select',{'aria-label':'Playback speed',onchange(){audio.playbackRate=+this.value}},[.5,.75,1,1.25,1.5,2].map(v=>h('option',{value:String(v),selected:v==(audio.playbackRate||1)},v+'×'))))))))
  ribbon()}
 const rows=$('.rows');els.clear();rows.replaceChildren(...D.rows.map((r,i)=>rowEl(r,i)));side();if(y!=null)$('.sheet').scrollTop=y
 $('.title').value=D.name;$('.un').disabled=!undo.length;$('.re').disabled=!redo.length;cur=curW=-1;V.draw();tickUI()}
function rowEl(r,i){const isNew=!i||D.rows[i-1].spk!=r.spk,at=focusRow==r.id
 const e=h('.row'+(isNew?'.new':'')+(due(r)?'.todoline':'')+(at?'.at':''),{style:col(r.spk)},
  due(r)&&noOf(r)?h('span.no.num',{'aria-label':'Correction '+noOf(r)},String(noOf(r))):null,
  h('button.t.num',{title:'Listen from here',onclick:()=>playFrom(r.s)},clock(r.s)),
  h('.body',h('button.who',{title:'Change who says this',onclick(){whoMenu(this,r)}},nameOf(r.spk),ico('down')),at&&due(r)?why(r):fixes.on?.id==r.id&&fixes.bar(r),textEl(r)))
 els.set(r.id,e);return e}
// Every place to check has a number that stays the same while you work.
const asked=r=>(r.alts||[]).filter(a=>a.kind=='ask'||a.kind=='who')
function number(){let n=0,f=0;for(const r of D.rows){for(const a of r.alts||[])if(a.kind=='fixed')a.no=++f;const q=asked(r);if(q.length)q.forEach(a=>a.no=++n);else if(r.flags.length)r.no=++n}number.all=n;number.fixed=f}
const noOf=r=>openAlt(r)?.no??r.no??asked(r).at(-1)?.no
function why(r){const e=whyBar(r),n=noOf(r);if(n)e.prepend(h('b.cno.num',`Correction ${n} of ${number.all}`));return e}
function whyBar(r){const a=openAlt(r);if(a)return altBar(r,a);if(r.flags.includes('new'))return h('.why',h('span',WHY.new),h('button',{onclick:()=>hear(r)},'Listen again'),h('button',{onclick(){const n=nextDue(r);change(()=>{D.rows.splice(D.rows.indexOf(r),1);focusRow=null});onward(n)}},'Leave it out'),h('button.yes',{title:'Ctrl+Enter',onclick:()=>right(r)},'Add it'))
 return h('.why',h('span',r.guess&&why.open==r.id?`A guess, often wrong: “${r.guess}”`:WHY[['ask','new','deep','gap','recovered','overlap','speaker','words'].find(f=>r.flags.includes(f))]),h('button',{onclick:()=>hear(r)},'Listen again'),r.guess&&r.flags.includes('gap')&&why.open!=r.id&&h('button',{title:'Listen first: seeing a guess can make you hear it',onclick(){why.open=r.id;draw(true)}},'Show a guess'),r.guess&&why.open==r.id&&h('button',{onclick(){const n=nextDue(r);change(()=>{r.text=r.guess;r.words=[];retime(r);r.done=true;focusRow=null});onward(n)}},'Use this'),['gap','recovered','deep'].some(f=>r.flags.includes(f))&&h('button',{onclick(){const n=nextDue(r);change(()=>{D.rows.splice(D.rows.indexOf(r),1);focusRow=null});onward(n)}},'Remove line'),r.text!=INAUDIBLE&&h('button',{title:'Writes [inaudible] over the underlined words, or the whole line if the line itself is in doubt',hidden:r.flags.every(f=>f=='overlap'||f=='speaker'),onclick:()=>cantHear(r)},"Can't hear it"),h('button.yes',{title:'Ctrl+Enter',onclick:()=>right(r)},'Looks right'))}
function textEl(r){const t=h('.text',{contenteditable:'plaintext-only',spellcheck:'true',role:'textbox','aria-label':'What '+nameOf(r.spk)+' says at '+clock(r.s)});paintText(t,r)
 let before=null
 t.onfocus=()=>{before=snap();t.dirty=false}
 t.oninput=()=>{if(!t.dirty){t.dirty=true;undo.push(before);redo=[];$('.un').disabled=false}r.text=t.textContent.replace(/\s+/g,' ').trim();retime(r);save()}
 t.onblur=()=>{if(!t.dirty)return;t.dirty=false;if(!r.text){r.text=INAUDIBLE;r.words=[]}if(D?.rows.includes(r)){if(due(r)&&!stillOpen(r)){r.done=true;els.get(r.id)?.classList.remove('todoline');save()}paintText(t,r);side()}}
 t.onclick=()=>{const w=wordAt(r,t);if(w&&!t.dirty)seek(w.s)}
 t.onkeydown=e=>{if(e.key=='Enter'&&!e.ctrlKey){e.preventDefault();split(r,t)}
  else if(e.key=='Backspace'&&caret(t)==0&&getSelection().isCollapsed){e.preventDefault();joinUp(r)}
  else if((e.ctrlKey||e.metaKey)&&'zy'.includes(e.key.toLowerCase())&&!t.dirty){e.preventDefault();t.blur();e.key.toLowerCase()=='z'&&!e.shiftKey?step(undo,redo):step(redo,undo)}
  else if(e.key=='Escape')t.blur()}
 return t}
function paintText(t,r){if(!r.words.length){t.textContent=r.text;return}
 const mark={};for(const a of r.alts||[]){if(a.kind=='who'||a.kind=='back'||a.done)continue;const i=altAt(r,a);if(i<0)continue;if(a.n)for(let k=i;k<i+a.n;k++)mark[k]=a.kind=='fixed'?'.fix':'.low';else if(a.kind!='fixed')mark[i]=a.before?'.before':'.after'}
 const out=[];r.words.forEach((w,i)=>{if(i&&!glued(r.words[i-1].t,w.t))out.push(' ');out.push(h('span'+(mark[i]||(w.p<.45&&due(r)&&/[\p{L}\p{N}]/u.test(w.t)?'.low':'')),w.t))});t.replaceChildren(...out)}
const cjk=/[\u3040-\u30ff\u3400-\u9fff\uff00-\uffef]/
const glued=(a,b)=>cjk.test(a.slice(-1))&&cjk.test(b[0])
function caret(t){const s=getSelection();if(!s.rangeCount||!t.contains(s.anchorNode))return-1;const r=document.createRange();r.selectNodeContents(t);r.setEnd(s.anchorNode,s.anchorOffset);return r.toString().length}
function setCaret(t,n){t.focus();const w=document.createTreeWalker(t,4);let x;while(x=w.nextNode()){if(n<=x.length){getSelection().collapse(x,n);return}n-=x.length}getSelection().selectAllChildren(t);getSelection().collapseToEnd()}
function wordAt(r,t){let n=caret(t);if(n<0||!r.words.length)return;for(let i=0,p=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))p++;p+=r.words[i].t.length;if(n<=p)return r.words[i]}}
// Edited words keep the time of the words they replace, so highlighting and subtitles stay in step.
function retime(r){const a=r.words,b=r.text.split(' ').filter(Boolean),k=x=>x.toLowerCase().replace(/[^\p{L}\p{N}]/gu,'')||x
 if(!b.length)return void(r.words=[]);let i=0;while(i<a.length&&i<b.length&&k(a[i].t)==k(b[i]))i++
 let j=0;while(j<a.length-i&&j<b.length-i&&k(a[a.length-1-j].t)==k(b[b.length-1-j]))j++
 const n=b.length-i-j,cut=a.slice(i,a.length-j),s=cut[0]?.s??a[i-1]?.e??r.s,e=Math.max(s,cut.at(-1)?.e??a[a.length-j]?.s??r.e),d=(e-s)/Math.max(1,n)
 r.words=[...a.slice(0,i).map((w,x)=>({...w,t:b[x]})),...b.slice(i,i+n).map((t,x)=>({t,s:Math.round(s+d*x),e:Math.round(s+d*(x+1)),p:1})),...a.slice(a.length-j).map((w,x)=>({...w,t:b[b.length-j+x]}))]}
function split(r,t){const n=caret(t),txt=t.textContent,A=txt.slice(0,n).trim(),B=txt.slice(n).trim();if(!A||!B)return;t.dirty=false
 let id;change(()=>{r.text=txt.replace(/\s+/g,' ').trim();retime(r);const c=Math.min(r.words.length-1,Math.max(1,A.split(/\s+/).length)),w=r.words.splice(c),at=w[0]?.s??Math.round((r.s+r.e)/2);id=nextId()
  D.rows.splice(D.rows.indexOf(r)+1,0,{...r,id,s:at,text:B.replace(/\s+/g,' '),words:w});r.e=Math.max(r.s+50,Math.min(at,r.words.at(-1)?.e??at));r.text=A.replace(/\s+/g,' ')})
 const e=els.get(id);setCaret($('.text',e),0);whoMenu($('.text',e),D.rows.find(x=>x.id==id),'Who says the second part?')}
function joinUp(r){const i=D.rows.indexOf(r);if(i<1)return;const p=D.rows[i-1],n=p.text.length+1;$('.text',els.get(r.id)).dirty=false
 change(()=>{if(!p.words.length)p.words=[{t:p.text,s:p.s,e:p.e,p:1}];if(!r.words.length)r.words=[{t:r.text,s:r.s,e:r.e,p:1}];p.text+=' '+r.text;p.words=[...p.words,...r.words];p.e=Math.max(p.e,r.e);const d=due(r)||due(p);p.flags=[...new Set([...(due(p)?p.flags:[]),...(due(r)?r.flags:[])])];p.done=!d&&p.flags.length>0;D.rows.splice(i,1)});setCaret($('.text',els.get(p.id)),n)}

function whoMenu(at,r,title,give=i=>setWho(r,i)){const m=menu(at,[title&&h('div',{style:'padding:7px 10px;font-weight:600'},title),D.speakers.map((s,i)=>h('button',{style:col(i),role:'menuitem',onclick(){closeMenu();if(i!=r.spk)change(()=>give(i))}},h('i'),h('span.cut',{style:'max-width:200px'},s.name),h('span.key',i==r.spk?'✓':i<9?i+1:''))),h('hr'),
  h('button',{role:'menuitem',onclick(){closeMenu();ask('New speaker','Name',`Speaker ${D.speakers.length+1}`,v=>change(()=>{D.speakers.push({name:v});give(D.speakers.length-1)}))}},'New speaker…')])
 m.onkeydown=e=>{const b=$$('button',m),i=b.indexOf(document.activeElement);if(e.key>='1'&&e.key<='9'&&D.speakers[e.key-1]){e.preventDefault();b[e.key-1].click()}else if(e.key=='ArrowDown'||e.key=='ArrowUp'){e.preventDefault();b[(i+(e.key=='ArrowDown'?1:-1)+b.length)%b.length].focus()}}}
// Select words, then say who said them: the row is cut around the selection.
function picked(){const q=getSelection();if(!q.rangeCount||q.isCollapsed)return;const g=q.getRangeAt(0),t=(g.startContainer.nodeType==3?g.startContainer.parentElement:g.startContainer).closest?.('.text');if(!t||!t.contains(g.endContainer))return
 const r=D?.rows.find(r=>els.get(r.id)?.contains(t));if(!r||r.words.length<2)return;const c=document.createRange();c.selectNodeContents(t);c.setEnd(g.startContainer,g.startOffset);const a=c.toString().length,b=a+g.toString().length;let from=-1,to=-1
 for(let i=0,p=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))p++;const e=p+r.words[i].t.length;if(e>a&&p<b){if(from<0)from=i;to=i}p=e}
 return from<0?null:{r,from,to,box:g.getBoundingClientRect()}}
function giveWords(r,from,to,i){const say=w=>w.reduce((x,y,k)=>x+(k&&!glued(w[k-1].t,y.t)?' ':'')+y.t,''),w=r.words,parts=[[w.slice(0,from),r.spk],[w.slice(from,to+1),i],[w.slice(to+1),r.spk]].filter(p=>p[0].length);let id=nextId()
 const out=parts.map(([w,spk],k)=>({...r,id:k?id++:r.id,spk,words:w,text:say(w),s:k?w[0].s:r.s,e:k==parts.length-1?r.e:w.at(-1).e,flags:spk==r.spk?r.flags:r.flags.filter(f=>f=='words')}));D.rows.splice(D.rows.indexOf(r),1,...out)}
// Everything from one word up to the next change of speaker.
function giveFrom(r,from,i){const at=D.rows.indexOf(r),was=r.spk;let end=at+1;while(end<D.rows.length&&D.rows[end].spk==was)end++
 D.rows.slice(at+1,end).forEach(x=>setWho(x,i));if(from>0)giveWords(r,from,r.words.length-1,i);else setWho(r,i)}
const label=(r,a,b)=>{const q=r.words.slice(a,b+1).map(w=>w.t).join(' ');return'“'+(q.length>26?q.slice(0,25)+'…':q)+'”'}
// The selected words, or the one the caret is in.
function target(){const p=picked();if(p)return p;const t=document.activeElement?.closest?.('.text');if(!t)return;const r=D.rows.find(r=>els.get(r.id)?.contains(t)),w=r&&wordAt(r,t);return w&&{r,from:r.words.indexOf(w),to:r.words.indexOf(w)}}
function give(p,i,rest){if(i==p.r.spk)return;const s=p.r.words[p.from]?.s,t=$('.text',els.get(p.r.id));if(t)t.dirty=false;$('.pill')?.remove()
 const say=rest?`${label(p.r,p.from,p.from)} and what follows`:label(p.r,p.from,p.to);change(()=>rest?giveFrom(p.r,p.from,i):giveWords(p.r,p.from,p.to,i))
 const n=D.rows.find(r=>r.spk==i&&r.words.some(w=>w.s==s));if(n)setCaret($('.text',els.get(n.id)),0);toast(`${say}: ${nameOf(i)}`)}
// Put [inaudible] in place of words, or between two words when from > to.
function mute(r,from,to){const w=r.words;if(!w.length){r.text=INAUDIBLE;return}const s=w[from]&&from<=to?w[from].s:w[from-1]?.e??r.s,e=from<=to?w[to].e:w[from]?.s??r.e
 w.splice(from,to-from+1,{t:INAUDIBLE,s,e:Math.max(e,s+40),p:1});for(let i=w.length-1;i>0;i--)if(w[i].t==INAUDIBLE&&w[i-1].t==INAUDIBLE){w[i-1].e=w[i].e;w.splice(i,1)}
 r.text=w.reduce((x,y,i)=>x+(i&&!glued(w[i-1].t,y.t)?' ':'')+y.t,'')}
// The selection, the word the caret is in, or the gap the caret is in. Otherwise a new line at the playing position.
function unheard(){const p=picked(),t=document.activeElement?.closest?.('.text'),r=p?p.r:t&&D.rows.find(r=>els.get(r.id)?.contains(t));if(!r)return newLine()
 let a=p?.from,b=p?.to;if(!p&&r.words.length){const n=caret(t);let q=0;a=r.words.length;b=a-1;for(let i=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))q++;const e=q+r.words[i].t.length;if(n<=q){a=i;b=i-1;break}if(n<e){a=b=i;break}q=e}}
 const box=$('.text',els.get(r.id));box.dirty=false;$('.pill')?.remove();change(()=>mute(r,a,b))}
function cantHear(r){const n=nextDue(r);change(()=>{const low=r.words.map(w=>w.p<.45&&/[\p{L}\p{N}]/u.test(w.t));if(low.some(Boolean)&&!r.flags.some(f=>f=='deep'||f=='recovered')){for(let i=low.length-1;i>=0;i--)if(low[i]){let a=i;while(a&&low[a-1])a--;mute(r,a,i);i=a}}else{r.text=INAUDIBLE;r.words=[]}r.done=true;focusRow=null});onward(n)}
function newLine(){if(!audio.src)return;const t=Math.round(now());audio.pause();document.activeElement?.blur();whoMenu($('.play'),{spk:-1},`Who can't be heard at ${clock(t)}?`,i=>{const id=nextId(),s=Math.max(0,t-1200);D.rows.push({id,s,e:Math.max(t,s+300),spk:i,text:INAUDIBLE,words:[],flags:[],done:true,guess:''});D.rows.sort((a,b)=>a.s-b.s);focusRow=null
  setTimeout(()=>{const e=els.get(id);e?.scrollIntoView({block:'center'});e?.animate([{background:'color-mix(in srgb,var(--focus) 26%,transparent)'},{background:'transparent'}],1200)})})}
function wordMenu(p,at){const sect=(title,rest)=>[h('div',{style:'padding:7px 10px 4px;font-weight:600'},title),D.speakers.map((s,i)=>i==p.r.spk?null:h('button',{style:col(i),role:'menuitem',onclick(){closeMenu();give(p,i,rest)}},h('i'),h('span.cut',{style:'max-width:200px'},s.name),h('span.key',i<9?(rest?'Alt Shift ':'Alt ')+(i+1):''))),
  h('button',{role:'menuitem',onclick(){closeMenu();ask('New speaker','Name',`Speaker ${D.speakers.length+1}`,v=>{D.speakers.push({name:v});give(p,D.speakers.length-1,rest)})}},'New speaker…')]
 const m=menu(at,[sect('Who says '+label(p.r,p.from,p.to)+'?',false),h('hr'),sect('From here to the next speaker',true),h('hr'),h('button',{role:'menuitem',onclick(){closeMenu();change(()=>mute(p.r,p.from,p.to))}},"Can't hear it: write [inaudible]",h('span.key','Ctrl I'))]);m.onkeydown=e=>{const b=$$('button',m),i=b.indexOf(document.activeElement);if(e.key=='ArrowDown'||e.key=='ArrowUp'){e.preventDefault();b[(i+(e.key=='ArrowDown'?1:-1)+b.length)%b.length].focus()}}}
addEventListener('contextmenu',e=>{const t=e.target.closest?.('.text');if(!t||!D||e.shiftKey)return;let p=picked();if(!p||!els.get(p.r.id)?.contains(t)){const c=document.caretRangeFromPoint(e.clientX,e.clientY);if(!c)return;t.focus();getSelection().collapse(c.startContainer,c.startOffset);p=target()}if(p){e.preventDefault();$('.pill')?.remove();wordMenu(p,{left:e.clientX,bottom:e.clientY,top:e.clientY})}})
function pill(){$('.pill')?.remove();const p=picked();if(!p||$('.menu,dialog'))return;const b=h('button.main.pill',{onmousedown:e=>e.preventDefault(),onclick(){const at=b.getBoundingClientRect();b.remove();document.activeElement?.blur();const q=p.r.words.slice(p.from,p.to+1).map(w=>w.t).join(' ');whoMenu(at,p.r,`Who says “${q.length>26?q.slice(0,25)+'…':q}”?`,i=>giveWords(p.r,p.from,p.to,i))}},'Who said this?');document.body.append(b)
 b.style.left=Math.max(8,Math.min(innerWidth-b.offsetWidth-8,p.box.left+p.box.width/2-b.offsetWidth/2))+'px';b.style.top=(p.box.top>90?p.box.top-46:p.box.bottom+8)+'px'}
addEventListener('mouseup',e=>{if(!e.target.closest?.('.pill'))setTimeout(pill)});addEventListener('keyup',e=>{if(e.shiftKey||e.key=='Shift')pill()})
document.addEventListener('selectionchange',()=>{if(getSelection().isCollapsed)$('.pill')?.remove()});document.addEventListener('scroll',()=>$('.pill')?.remove(),true)
function setWho(r,i){r.spk=i;r.flags=r.flags.filter(f=>f!='speaker')}
function ask(title,label,value,fn){const i=h('input',{type:'text','aria-label':label,value,maxlength:'60',style:'width:100%;margin-top:14px'}),d=box('.small',h('form',{method:'dialog',onsubmit(){const v=i.value.trim();if(v)fn(v)}},h('h2',title),i,h('.end',h('button.line',{type:'button',onclick:()=>d.close()},'Cancel'),h('button.main','Save'))));i.select()}

function side(){const s=$('.side');if(!s)return;const y=s.scrollTop,talk=D.speakers.map((_,i)=>D.rows.filter(r=>r.spk==i).reduce((a,r)=>a+r.e-r.s,0)),all=talk.reduce((a,b)=>a+b,0)||1
 fill(s,h('section.todo',h('b'),h('p'),h('button',{onclick(){this.textContent=='Go to the first one'?goTo(firstDue()):onward(nextDue())}},' ')),
  h('section',h('h2','Speakers'),D.speakers.map((p,i)=>talk[i]||!/^Speaker \d+$/.test(p.name)?h('.person',{style:col(i)},h('i',i<9?String(i+1):''),h('input',{type:'text','aria-label':'Name of '+p.name,value:p.name,maxlength:'60',spellcheck:'false',onfocus(){this.select()},onkeydown(e){if(e.key=='Enter')this.blur()},onchange(){const v=this.value.trim();if(!v)return void(this.value=p.name);const o=D.speakers.findIndex((q,k)=>k!=i&&q.name.toLowerCase()==v.toLowerCase());if(o>=0)merge(i,o);else change(()=>D.speakers[i]={name:v})}}),h('small.num',Math.round(talk[i]/all*100)+'%'),
    h('button.bare.icon',{'aria-label':'More for '+p.name,onclick(){menu(this,[h('button',{onclick(){closeMenu();const r=D.rows.filter(r=>r.spk==i).sort((a,b)=>(b.e-b.s)-(a.e-a.s))[0];r&&hear(r)}},'Hear this voice'),...D.speakers.map((q,k)=>k!=i&&talk[k]?h('button',{style:col(k),onclick(){closeMenu();merge(i,k)}},h('i'),'Same person as '+q.name):null)])}},ico('more'))):null),
   D.mixed!=null&&talk[D.mixed]?h('.hint',h('p',`${nameOf(D.mixed)} may be two people with similar voices.`),h('div',h('button.line',{onclick(){relabel(D.speakers.length+1)}},'Separate them'),h('button.bare',{onclick(){change(()=>D.mixed=null)}},'No, one person'))):null,
   D.word?h('button.line',{onclick:whoIs},'Who is who'):h('button.line',{onclick(){recheck(this)}},'Wrong number of speakers?')),
  D.word||D.spelled?.length?fixes.side():null,
  h('section.keysbox',h('h2','Shortcuts'),h('.keys',h('b','Ctrl Space'),'Play or pause',h('b','Alt ← →'),'Back or forward 3 s',h('b','Alt 1–9'),'Give this word, or the selection, to that speaker',h('b','Alt Shift 1–9'),'Give it and what follows, up to the next speaker',h('b','Right-click'),'The same, as a menu',h('b','Ctrl I'),'Write [inaudible] over this word or selection. While playing, add a line',h('b','Enter'),'Split the line',h('b','Backspace'),'At the start, join lines',h('b','Ctrl Enter'),'Looks right, next')));ahead();s.scrollTop=y}
async function merge(a,b){const x=nameOf(a),y=nameOf(b);if(await confirmBox('Same person?',`Every line by ${x} will be given to ${y}.`,'Combine'))change(()=>{D.rows.forEach(r=>{if(r.spk==a)r.spk=b;if(r.spk>a)r.spk--});D.speakers.splice(a,1)});else side()}
async function relabel(n){closeMenu();await save.now();try{await api('relabel',{doc:D,speakers:n});working()}catch(e){fail(e)}}
function recheck(at){const go=relabel;menu(at,[h('div',{style:'padding:7px 10px;max-width:250px;color:var(--soft)'},'How many people speak? The words and your edits stay. Who said each line is worked out again.'),h('button',{onclick:()=>go(0)},'Not sure'),[1,2,3,4,5,6,7,8,9,10].map(n=>h('button',{onclick:()=>go(n)},count(n,'person','people')))])}

// Checking only moves forward: from the line being checked, or else from the playing position.
const atRow=()=>{const r=focusRow&&D.rows.find(r=>r.id==focusRow),t=now();return r&&(!audio.src||wanted||t>=Math.min(r.s,...(r.alts||[]).map(a=>a.s-900))-900&&t<=Math.max(r.e,...(r.alts||[]).map(a=>a.e+500))+900)?r:null}
const from=()=>{const t=now(),i=D.rows.findIndex(r=>r.s>=t-300);return i<0?D.rows.length:i}
function nextDue(after=atRow()){return D.rows.slice(after?D.rows.indexOf(after)+1:from()).find(due)||null}
function goTo(r){if(!r)return;focusRow=r.id;draw(true);const e=els.get(r.id);e.scrollIntoView({block:'center'});hear(r)}
const firstDue=()=>D.rows.find(due)
function onward(n){if(n)return goTo(n);audio.pause();firstDue()?toast('Nothing more to check from here on','Go to the first one',()=>goTo(firstDue())):toast('Nothing left to check')}
function right(r){const a=openAlt(r);if(a)return settle(r,a);const n=nextDue(r);change(()=>{r.done=true;focusRow=null});onward(n)}
// The count follows the recording: what is behind you is no longer in the big number.
function ahead(){const b=$('.todo');if(!b||!D)return;const f=atRow(),k=f?D.rows.indexOf(f):from(),all=D.rows.filter(due).length,n=D.rows.slice(k).filter(due).length,old=all-n
 b.classList.toggle('clear',!all);const[t,p,go]=[$('b',b),$('p',b),$('button',b)];go.hidden=!all
 const say=!all?['Nothing left to check','Give the whole recording a last listen before you rely on it.','']:n?[count(n,'line')+' to check',old?`From here to the end. ${count(old,'earlier line')} not checked.`:'Verbatim plays each one, you confirm or fix it.',f&&due(f)?'Skip to the next one':'Check the next one']:['None left from here',`${count(old,'earlier line')} not checked.`,'Go to the first one']
 ;[t,p,go].forEach((e,i)=>{if(e.textContent!=say[i])e.textContent=say[i]})}
function hear(r,a=openAlt(r)){playFrom(Math.max(0,a?a.s-1500:r.s-400));stopAt=a?a.e+1200:r.e+500;if(wanted)wanted[1]=stopAt}

/* ---------- Checking a transcript somebody else made ---------- */
const cutq=(x,n=46)=>{x=x.replace(/[,.;:]+$/,'');return'“'+(x.length>n?x.slice(0,n-1)+'…':x)+'”'}
const altAt=(r,a)=>r.words.findIndex(w=>w.s==a.at)
const openAlt=r=>(r.alts||[]).find(a=>!a.done&&(a.kind=='who'||a.kind=='ask'&&altAt(r,a)>=0))
// After typing: a place whose word is gone has been dealt with.
const stillOpen=r=>{for(const a of r.alts||[])if(a.kind=='ask'&&altAt(r,a)<0)a.done=true;return!!openAlt(r)}
const altText=(r,a)=>{const i=altAt(r,a);return i<0?'':r.words.slice(i,i+a.n).map(w=>w.t).join(' ')}
function putWords(r,a,say){let i=altAt(r,a);if(i<0)return;const old=r.words.slice(i,i+a.n),t=say.split(' ').filter(Boolean);if(!a.n&&!a.before)i++
 const s=old[0]?.s??Math.max(a.s,(r.words[i-1]?.s??-1)+1),e=Math.max(s+t.length*2,old.at(-1)?.e??a.e),d=(e-s)/Math.max(1,t.length);r.words.splice(i,a.n,...t.map((x,k)=>({t:x,s:Math.round(s+d*k),e:Math.round(s+d*(k+1)),p:1})))
 a.n=t.length;if(t.length){a.at=s;a.before=false}r.text=r.words.map(w=>w.t).join(' ')||INAUDIBLE}
// One place is settled: take what was heard, or (say == null) keep the text.
function settle(r,a,say=null){const n=nextDue(r);let more;change(()=>{if(say!=null){if(a.kind=='who'){const i=D.speakers.findIndex(s=>s.name==say);if(i>=0)r.spk=i}else putWords(r,a,say)}a.done=true;more=openAlt(r);if(!more){r.flags=r.flags.filter(f=>f!='ask');if(!r.flags.length)r.done=true;if(!due(r))focusRow=null}})
 if(due(r)){draw(true);hear(r)}else onward(n)}
function altBar(r,a){const was=altText(r,a),again=h('button',{onclick:()=>hear(r,a)},'Listen again'),yes=(t,say)=>h('button.yes',{title:say==null?'Ctrl+Enter':'',onclick:()=>settle(r,a,say)},t),no=(t,say=null)=>h('button',{title:say==null?'Ctrl+Enter':'',onclick:()=>settle(r,a,say)},t)
 if(a.kind=='who')return h('.why',h('span',`The transcript gives this to ${nameOf(r.spk)}. It sounds like ${a.say}.`),again,no('Keep '+nameOf(r.spk)),yes('Change to '+a.say,a.say))
 const or=a.or?no('Use '+cutq(a.or,24),a.or):null
 if(!a.n)return h('.why',h('span','Missing in the transcript: '+cutq(a.say,90)),again,or,no('Leave it out'),yes('Add it',a.say))
 if(!a.say)return h('.why',h('span',`I don't hear ${cutq(was,90)} on the recording.`),again,or,no('Keep it'),yes('Remove it',''))
 return h('.why',h('span',`Written: ${cutq(was,70)}. I hear ${cutq(a.say,70)}.`),again,or,no('Keep '+cutq(was,24)),yes('Use '+cutq(a.say,24),a.say))}

const fixes={on:null,all:()=>D.rows.flatMap(r=>(r.alts||[]).filter(a=>a.kind=='fixed'&&(altAt(r,a)>=0)).map(a=>({id:r.id,a}))),
 go(step=1){const l=fixes.all(),i=fixes.on?l.findIndex(x=>x.a==fixes.on.a):-1,n=l[i<0?0:i+step];fixes.on=n||null;focusRow=null;draw(true);if(!n){audio.pause();toast('That was the last correction');return}els.get(n.id).scrollIntoView({block:'center'});hear(D.rows.find(r=>r.id==n.id),n.a)},
 bar(r){const a=(r.alts||[]).find(x=>x.at==fixes.on.a.at&&x.s==fixes.on.a.s&&x.kind=='fixed');if(!a)return null;fixes.on.a=a;const now=altText(r,a);return h('.why.did',h('b.cno.num',`Change ${a.no} of ${number.fixed}`),h('span',a.was?now?`Changed ${cutq(a.was)} to ${cutq(now)}.`:`Removed ${cutq(a.was)}.`:`Added ${cutq(now)}.`),h('button',{onclick:()=>hear(r,a)},'Listen again'),h('button',{onclick(){const l=fixes.all(),n=l[l.findIndex(x=>x.a==a)+1];change(()=>{putWords(r,a,a.was);a.kind='back'});fixes.on=n||null;if(n){draw(true);els.get(n.id).scrollIntoView({block:'center'});hear(D.rows.find(r=>r.id==n.id),n.a)}else draw(true)}},'Put it back'),h('button.yes',{onclick:()=>fixes.go()},'Next'))},
 side(){const n=D.word?fixes.all().length:0,sp=D.spelled||[],u=[...new Map(sp.map(p=>[p.join(),p])).values()];if(!n&&!sp.length)return null
  return h('section',h('h2','Changed for you'),n?h('button.line',{onclick(){fixes.on=null;fixes.go()}},`Look through ${count(n,'correction')}`):null,sp.length?h('button.line',{onclick(){box('.small',h('div',h('h2','UK spelling'),h('p.soft',u.map(p=>`${p[0]} → ${p[1]}`).join(', ')),h('.end',h('button.main',{onclick(){this.closest('dialog').close()}},'Done'))))}},`UK spelling: ${count(sp.length,'word')}`):null)}}

const nameless=()=>D.speakers.some((s,i)=>/^(Speaker \d+|No name)$/.test(s.name)&&D.rows.some(r=>r.spk==i))
/* The first person who asks is QUESTION, the next QUESTION 1, then QUESTION 2. */
function whoIs(){audio.pause();const back=now();const first=i=>D.rows.findIndex(r=>r.spk==i),l=D.speakers.map((s,i)=>({i,name:/^(Speaker \d+|No name|QUESTION( \d+)?)$/.test(s.name)?'':s.name,kind:/^QUESTION/.test(s.name)?'ask':'name',at:first(i)})).filter(p=>p.at>=0).sort((a,b)=>a.at-b.at)
 const q=()=>{let n=0;for(const p of l)p.q=p.kind=='ask'?(n++?`QUESTION ${n-1}`:'QUESTION'):''}
 const d=box('.who-box',h('div')),draw=()=>{q();fill(d,h('h2','Who is who?'),h('p.soft','Play each voice, then say who it is. The first person who asks is QUESTION, the next QUESTION 1, and so on.'),...l.map(p=>{const best=D.rows.filter(r=>r.spk==p.i&&r.words.length).sort((a,b)=>(b.e-b.s)-(a.e-a.s)).slice(0,5),line=best[(p.k||0)%Math.max(1,best.length)]
   return h('.voice',{style:col(p.i)},h('button.line',{'aria-label':'Play this voice',onclick(){if(p.heard)p.k=(p.k||0)+1;p.heard=1;const r=best[(p.k||0)%best.length];playFrom(Math.max(0,r.s-200));stopAt=Math.min(r.e+300,r.s+9000);$('small',this.parentElement).textContent=cutq(r.text,80)}},ico('play'),p.heard?'Another':'Play'),h('small',line?cutq(line.text,80):''),
    h('select',{'aria-label':'Who this is',onchange(){p.kind=this.value;draw()}},[['ask','Asks questions'],['name','Someone else'],...l.filter(o=>o!=p&&!/^=/.test(o.kind)).map(o=>['='+o.i,'Same person as '+(o.q||o.name||D.speakers[o.i].name)])].map(([v,t])=>h('option',{value:v,selected:v==p.kind},t))),
    p.kind=='ask'?h('b.num',p.q):p.kind=='name'?h('input',{type:'text',placeholder:'Name as it should be written','aria-label':'Name',value:p.name,maxlength:'60',spellcheck:'false',oninput(){p.name=this.value}}):h('span'))}),
   h('.end',h('button.bare',{onclick(){audio.pause();seek(back);d.close()}},'Later'),h('button.main',{onclick(){audio.pause();seek(back);d.close();change(()=>{q();const to=D.speakers.map((_,i)=>i);for(const p of l){if(p.kind[0]=='=')to[p.i]=+p.kind.slice(1);else D.speakers[p.i]={name:p.q||p.name.trim()||D.speakers[p.i].name}}
     D.rows.forEach(r=>{r.spk=to[r.spk]??r.spk;r.flags=r.flags})})}},'Done')))};draw()}

async function saveWord(){if(D.fresh&&nameless()&&!await confirmBox('Some speakers have no name yet','They would be written as “Speaker 1” and so on.','Save anyway'))return whoIs();const n=D.rows.filter(due).length
 if(n&&!await confirmBox(`${count(n,'line')} not checked`,'Those lines are saved the way the transcript had them. Lines that were missing are left out.','Save anyway'))return
 try{await save.now();const r=await api('save-word',{doc:D});if(r.saved)toast('Saved '+r.saved,'Show file',()=>api('reveal'))}catch(e){fail(e,'The Word file could not be saved')}}

async function proofBox(p={}){S=await api('state');const s=S.settings,base=x=>x.split(/[\\/]/).pop();let t=await api('template-info').catch(()=>({name:''})),paste=false,use=!!t.name;const d=box('',h('div')),put=()=>api('settings',s).catch(fail)
 const ready=()=>(p.word||p.text?.trim())&&(p.id||p.path)&&(!use||t.plan)
 const draw=()=>{const plain=paste||/\.txt$/i.test(p.word||'');fill(d,h('h2','Check a transcript'),h('p.soft','Verbatim compares it with the recording, corrects small mistakes, asks you about the rest and saves a Word file. The original is not changed.'),
  h('.set',h('div',h('b','Transcript'),h('small',p.word?base(p.word):paste?'Paste the text below.':'A Word file, a text file, or pasted text.')),h('div.two',h('button.line',{async onclick(){const r=await api('pick',{word:true}).catch(fail);if(r?.path){p.word=r.path;p.text='';paste=false;draw()}}},'Choose file'),h('button.line',{onclick(){paste=true;p.word=null;draw();$('textarea',d).focus()}},'Paste text'))),
  paste?h('textarea',{rows:'7',placeholder:'Speaker A: …','aria-label':'Transcript text',oninput(){p.text=this.value;$('.main',d).disabled=!ready()}},p.text||''):null,
  h('.set',h('div',h('b','Recording'),h('small',p.id?p.name:p.path?base(p.path):'The audio or video it was made from.')),h('button.line',{async onclick(){const r=await api('pick').catch(fail);if(r?.path){p.path=r.path;p.id=null;draw()}}},'Choose file')),
  h('.set',h('div',h('b','Word template'),h('small',!use?(t.name?`Not used. ${t.name} is remembered.`:plain||!p.word?'None chosen. The result is a plain Word document.':'None chosen. The Word file keeps its own layout.'):t.plan?`${t.name}. Used every time until you change it.`:`${t.name}: show where the transcript goes.`)),h('div.two',t.name?h('button.line',{onclick(){use=!use;draw()}},use?"Don't use":'Use it'):null,h('button.line',{async onclick(){try{const r=await api('template');if(r.cancelled)return;t=r;use=true;S=await api('state');Object.assign(s,S.settings);draw();placeBox(t,x=>{t=x;draw()})}catch(e){fail(e,'This template cannot be used')}}},t.name?'Change':'Choose template'),use&&t.name?h('button.line',{onclick:()=>placeBox(t,x=>{t=x;draw()})},t.plan?'See result':'Show where'):null)),
  h('label.set',h('div',h('b','Keep every “um” and repeated word'),h('small','Turn off for a cleaned-up transcript.')),h('input',{type:'checkbox',checked:s.strict,onchange(){s.strict=this.checked;put()}})),
  h('label.set',h('div',h('b','UK spelling'),h('small','Colour, centre, realise.')),h('input',{type:'checkbox',checked:s.uk,onchange(){s.uk=this.checked;put()}})),
  h('.end',h('button.bare',{onclick:()=>d.close()},'Cancel'),h('button.main',{disabled:!ready(),async onclick(){this.disabled=true;try{const q={word:p.word,text:paste?p.text:'',id:p.id,path:p.path,language:lang,speakers:people,template:use};let r=await api('proof',q);if(r.open&&!await confirmBox('You checked this before','Open that check again, or start a new one? A new one replaces it.','Start again')){d.close();return open(r.open)}if(r.open)r=await api('proof',{...q,again:true});d.close();if(r.setup)return setup();leave();working()}catch(e){fail(e,'The check could not start');this.disabled=false}}},'Start')))};draw()}
// Where in the template does the transcript go, and how will it look?
function placeBox(t,done){const d=box('',h('div'));let a=null
 const draw=()=>fill(d,h('h2','Your template'),t.plan&&t.result&&a==null?h('div',h('p.soft','This is how a question and an answer will look.'),h('.paper',t.result.map(x=>h('p',x||'\u00a0'))),h('.end',h('button.bare',{onclick(){a=-1;draw()}},'The transcript goes somewhere else'),h('button.main',{onclick:()=>d.close()},'Looks right')))
  :h('div',h('p.soft',a>=0&&a!=null?'Now click the last line to replace. It can be the same line.':'Click the first line that the transcript should replace, such as a sample question.'),h('.paper.pick',t.lines.map(([i,x])=>h('button',{class:i==a?'on':'',async onclick(){if(a==null||a<0){a=i;draw()}else{try{t=await api('template-place',{first:a,last:i});a=null;done(t);draw()}catch(e){fail(e)}}}},x||'(empty line)'))),h('.end',h('button.bare',{onclick:()=>d.close()},'Close'))));draw()}

/* The picture follows the sound: the sound is the clock, the video is nudged to match. */
const film={v:null,open(id){const b=$('.film');if(!b)return;const v=film.v=h('video',{muted:true,playsinline:true,disablepictureinpicture:true,'aria-label':'Video'});v.muted=true;let made=false
  const size=h('button.film-size',{title:'Make the video bigger or smaller',onclick(e){e.stopPropagation();film.big=!film.big;film.show()}},film.big?'Smaller':'Bigger'),msg=h('p')
  b.replaceChildren(v,msg,size);b.hidden=false;film.show();v.onclick=toggle;v.onloadeddata=()=>{msg.textContent='';film.sync(true)}
  v.onerror=async()=>{if(film.v!=v||made)return;made=true;msg.textContent='Preparing the picture…';const k=setInterval(async()=>{if(film.v!=v)return clearInterval(k);const r=await api('film-progress').catch(()=>0);if(r&&r.p&&made!=2)msg.textContent=`Preparing the picture… ${Math.round(r.p*100)}%`},700)
   try{await api('film',{id});made=2;if(film.v==v){msg.textContent='';v.src='/film/'+id+'?copy'}}catch(e){made=2;if(film.v==v)msg.textContent=e.message}clearInterval(k)}
  v.src='/film/'+id},
 show(){$('.mid')?.classList.toggle('big',!!film.big&&!!film.v);const b=$('.film-size');if(b)b.textContent=film.big?'Smaller':'Bigger';V.draw?.()},
 close(){if(film.v){film.v.onerror=null;film.v.removeAttribute('src');film.v.load();film.v=null;api('film-stop').catch(()=>{})}},
 sync(jump){const v=film.v;if(!v||v.readyState<1)return;const t=audio.currentTime,d=v.currentTime-t;if(audio.paused){if(!v.paused)v.pause();if(Math.abs(d)>.05&&!v.seeking)v.currentTime=t;return}
  if(v.paused)v.play().catch(()=>{});if(jump||Math.abs(d)>.35){if(!v.seeking)v.currentTime=t+.03;v.playbackRate=audio.playbackRate}else v.playbackRate=audio.playbackRate*(Math.abs(d)<.04?1:d>0?.93:1.07)}}

/* The deep check works behind the transcript and only ever offers lines. */
const deep={st:null,async look(){const d=D;if(!d)return;const r=await api('deep',{id:d.id}).catch(()=>null);if(D!=d||!r)return;const was=JSON.stringify(deep.st);deep.st=r;if(r.clear){api('deep-seen');toast('Deep check finished. Nothing new was found.')}if(JSON.stringify(r)!=was)deep.show()},
 watch(){clearInterval(deep.k);deep.st=null;deep.key='';if(D.word)return;deep.look();deep.k=setInterval(deep.look,1500)},
 async start(mode){try{await api('deep-start',{id:D.id,mode});deep.look()}catch(e){fail(e,'The deep check cannot run now')}},
 async take(add){try{await save.now();const r=await api('deep-take',{doc:D,add});if(add)change(()=>{D.rows=r.rows;D.speakers=r.speakers;number()});deep.st=null;deep.look();if(add)goTo(D.rows.find(x=>due(x)&&x.flags.includes('deep')))}catch(e){fail(e)}},
 left(s){const m=Math.round(s/60);return m<1?'less than a minute left':m<60?`about ${m} min left`:`about ${Math.floor(m/60)} h ${m%60} min left`},
 show(){const b=$('.deep');if(!b)return;const r=deep.st,on=r&&(r.running||r.queued);b.hidden=!r||!(on||r.found||r.left||r.problem);if(b.hidden){deep.key='';return}
  const busy=on&&!/^deep/.test(r.stage)&&!r.queued,did=r.total-r.left,say=r.queued&&!r.running?'Deep check is waiting for its turn':!on?(r.problem?r.problem+' ':'')+(r.left?`The deep check has done ${did} of ${r.total} places.`:r.found?`The deep check found ${count(r.found,'more line')}.`:'')
   :/^deep/.test(r.stage)?`Deep check: ${did} of ${r.total} places${r.stage=='deep-gpu'?' on the graphics card':''}${r.eta!=null?', '+deep.left(r.eta):''}`:r.stage=='load'?'Deep check: opening the model…':`Deep check, step 1 of 2: working out who speaks when. ${clock(r.secs*1000)} so far, a long recording takes a few minutes.`
  const key=JSON.stringify([on,r.running,r.found,!!r.left,!!r.problem]);if(key!=deep.key){deep.key=key
   const add=r.found?h('button.line',{onclick:()=>deep.take(true)},on||r.left?`Add ${count(r.found,'line')} found so far`:r.found==1?'Add it':'Add them'):null,does=(n,arg)=>()=>api(n,{id:D.id,...arg}).then(deep.look,e=>fail(e,'The deep check cannot run now'))
   b.replaceChildren(h('p'),...(on?[h('i.meter')]:[]),h('div',...(on?[add,h('button.bare',{onclick:does('deep-stop')},'Stop')]:r.left?[h('button.line',{onclick:does('deep-start',{mode:'more'})},'Continue'),add,h('button.bare',{onclick:does('deep-drop')},'Discard')]:r.found?[add,h('button.bare',{onclick:()=>deep.take(false)},'No thanks')]:[h('button.bare',{onclick:does('deep-seen')},'Close')]).filter(Boolean)))}
  $('p',b).textContent=say;const m=$('.meter',b);if(m){m.classList.toggle('busy',busy);m.style.setProperty('--p',(r.total&&/^deep/.test(r.stage)?did/r.total*100:0)+'%')}}}

/* Find and replace */
function find(){const sh=$('.sheet');if($('.find'))return $('.find input').focus();let hits=[],at=-1
 const q=h('input',{type:'text',placeholder:'Find','aria-label':'Find'}),w=h('input',{type:'text',placeholder:'Replace with','aria-label':'Replace with'}),n=h('span.soft.num',{style:'min-width:74px'})
 const rx=()=>new RegExp(q.value.replace(/[.*+?^${}()|[\]\\]/g,'\\$&'),'gi')
 const run=()=>{hits=q.value?D.rows.filter(r=>rx().test(r.text)):[];at=-1;n.textContent=q.value?count(hits.length,'line'):''}
 const next=()=>{if(!hits.length)return;at=(at+1)%hits.length;const e=els.get(hits[at].id);e.scrollIntoView({block:'center'});e.animate([{background:'color-mix(in srgb,var(--focus) 26%,transparent)'},{background:'transparent'}],900);n.textContent=`${at+1} of ${hits.length}`}
 q.oninput=run;q.onkeydown=e=>{if(e.key=='Enter')next()}
 const bar=h('.find',{onkeydown(e){if(e.key=='Escape'){bar.remove();e.stopPropagation()}}},q,n,w,h('button.line',{onclick:next},'Next'),h('button.line',{onclick(){run();if(!hits.length)return;const k=hits.length;change(()=>hits.forEach(r=>{r.text=r.text.replace(rx(),()=>w.value).replace(/\s+/g,' ').trim()||INAUDIBLE;retime(r)}));toast('Replaced in '+count(k,'line'),'Undo',()=>step(undo,redo));run()}},'Replace all'),h('button.bare.icon',{'aria-label':'Close find',onclick:()=>bar.remove()},ico('x')))
 sh.prepend(bar);q.focus()}

async function moreMenu(at){if(D.word)return menu(at,[h('button',{onclick(){closeMenu();whoIs()}},'Who is who…'),h('button',{onclick(){closeMenu();newLine()}},'Add an [inaudible] line here',h('span.key','Ctrl I'))])
 S=await api('state');const no=S.deep_blocked,one=D.speakers.length<2,off=!!no||one,why=one?'There is only one speaker.':no
 menu(at,[h('button',{disabled:off,onclick(){closeMenu();deep.start('overlaps')}},'Check where people talk at once'),h('button',{disabled:off,onclick(){closeMenu();deep.start('all')}},'Check the whole recording (slow)'),off&&h('div',{style:'padding:2px 10px 8px;max-width:270px;color:var(--soft);font-size:13.5px'},why),h('hr'),h('button',{onclick(){closeMenu();newLine()}},'Add an [inaudible] line here',h('span.key','Ctrl I')),h('button',{onclick(){closeMenu();proofBox({id:D.id,name:D.name})}},'Check a transcript against this…'),h('button',{onclick(){closeMenu();redo_all()}},'Transcribe again…')])}
async function redo_all(){const src=D.src,l=D.language;if(!await confirmBox('Transcribe this again?','The words and speakers are worked out from the start. Your edits, speaker names and checks on this transcript are replaced. Export a copy first if you want to keep it.','Transcribe again'))return;await save.now();people=0;lang=l;begin(src,true)}
function exportMenu(at){const out=async kind=>{const times=$('.menu input').checked;closeMenu();try{const r=await api('export',{doc:D,kind,times});if(r.saved)toast('Saved '+r.saved,'Show file',()=>api('reveal'))}catch(e){fail(e,'The transcript could not be exported')}}
 menu(at,[h('button',{onclick:()=>out('docx')},'Word document'),h('button',{onclick:()=>out('txt')},'Plain text'),h('button',{onclick:()=>out('srt')},'Subtitles for a video'),h('hr'),h('button',{async onclick(){const times=$('.menu input').checked;closeMenu();await navigator.clipboard.writeText(D.rows.map(r=>(times?`[${clock(r.s)}] `:'')+nameOf(r.spk)+': '+r.text).join('\n\n'));toast('Copied')}},'Copy all text'),h('hr'),h('label',h('input',{type:'checkbox',checked:exportMenu.t!==false,onchange(){exportMenu.t=this.checked}}),'Include times')])}

/* ---------- Listening ---------- */
const now=()=>audio.currentTime*1000
function seek(ms){stopAt=null;if(audio.src)audio.currentTime=Math.min(D.ms,Math.max(0,ms))/1000;tickUI()}
let wanted=null
function playFrom(ms){if(!audio.src){wanted=[ms];return}seek(ms);audio.play()}
function toggle(){if(!audio.src)return;stopAt=null;audio.paused?audio.play():audio.pause()}
const skip=s=>seek(now()+s*1000)
audio.onplay=audio.onpause=()=>{const b=$('.play');if(b){b.replaceChildren(ico(audio.paused?'play':'pause'));b.setAttribute('aria-label',audio.paused?'Play':'Pause')}film.sync(true);if(!audio.paused)loop()}
audio.onseeked=()=>tickUI()
function loop(){if(audio.paused||!D)return;if(stopAt&&now()>=stopAt){stopAt=null;audio.pause()}tickUI(true);requestAnimationFrame(loop)}
function tickUI(follow){if(!D||!$('.clock'))return;film.sync();const t=now();$('.clock').textContent=`${clock(t)} / ${clock(D.ms)}`;$('.ribbon').setAttribute('aria-valuenow',Math.round(t/1000));$('.ribbon').setAttribute('aria-valuetext',clock(t));V.draw()
 let i=-1;for(let a=0,b=D.rows.length-1;a<=b;){const m=a+b>>1;if(D.rows[m].s<=t){i=m;a=m+1}else b=m-1}
 const r=D.rows[i],w=r&&t<=r.e+250?r.words.findLastIndex(w=>w.s<=t+40):-1,far=from();if(far!=ahead.at){ahead.at=far;ahead()}if(i==cur&&w==curW)return
 $('.now',root)?.classList.remove('now');const e=r&&els.get(r.id),x=e&&$('.text',e);if(w>=0&&!x.dirty)x.children[w]?.classList.add('now')
 if(i!=cur&&follow&&e&&!$('.text:focus')&&!focusRow){const b=e.getBoundingClientRect(),s=$('.sheet').getBoundingClientRect();if(b.top<s.top+50||b.bottom>s.bottom-90)$('.sheet').scrollTo({top:$('.sheet').scrollTop+b.top-s.top-s.height*.3,behavior:'smooth'})}
 cur=i;curW=w}
function boost(){boost.on=!boost.on;$('.boost').setAttribute('aria-pressed',String(boost.on));if(!boost.ctx){const c=boost.ctx=new AudioContext,s=c.createMediaElementSource(audio),k=c.createDynamicsCompressor(),g=c.createGain();k.threshold.value=-46;k.ratio.value=9;k.knee.value=14;k.attack.value=.004;k.release.value=.22;g.gain.value=3.2;boost.s=s;boost.k=k;k.connect(g).connect(c.destination)}
 boost.s.disconnect();boost.s.connect(boost.on?boost.k:boost.ctx.destination);boost.ctx.resume()}
// Each speaker has a lane. The shape is the real loudness; yellow ticks are lines still to check.
function ribbon(){const el=$('.ribbon'),cv=$('canvas',el),tip=$('.tip',el);let base=null,key=''
 V.draw=()=>{if(!D||!el.isConnected)return;const W=el.clientWidth,H=el.clientHeight,dpr=devicePixelRatio||1;if(!W)return
  const k=[W,H,dpr,document.documentElement.dataset.theme,!!peaks,D.rows.map(r=>r.spk+(due(r)?'!':'')+r.s).join()].join('|')
  if(k!=key){key=k;base=document.createElement('canvas');base.width=W*dpr;base.height=H*dpr;const g=base.getContext('2d');g.scale(dpr,dpr);const css=getComputedStyle(document.documentElement),v=n=>css.getPropertyValue(n).trim()
   const n=Math.max(1,D.speakers.length),top=9,lh=(H-top)/n,step=3;g.fillStyle=v('--line');for(let i=0;i<n;i++)g.fillRect(0,top+lh*(i+.5)-.5,W,1)
   for(const r of D.rows){g.fillStyle=v('--s'+r.spk%8);const a=r.s/D.ms*W,b=Math.max(a+2,r.e/D.ms*W);for(let x=Math.floor(a/step)*step;x<b;x+=step){if(x+step<a)continue;const p=peaks?peaks[Math.min(peaks.length-1,Math.floor(x/W*peaks.length))]:.4,q=Math.max(2,Math.min(lh-2,30)*(.18+.82*p));g.fillRect(x,top+lh*(r.spk+.5)-q/2,step-1,q)}}
   g.fillStyle=v('--mark');for(const r of D.rows)if(due(r))g.fillRect(r.s/D.ms*W-1,0,4,6);base.head=v('--head')}
  if(cv.width!=base.width||cv.height!=base.height){cv.width=base.width;cv.height=base.height}const g=cv.getContext('2d');g.clearRect(0,0,cv.width,cv.height);g.drawImage(base,0,0);g.fillStyle=base.head;g.fillRect(Math.round(now()/D.ms*W*dpr)-dpr,0,2*dpr,cv.height)}
 const ms=e=>{const b=el.getBoundingClientRect();return Math.max(0,Math.min(1,(e.clientX-b.left)/b.width))*D.ms}
 el.onpointerdown=e=>{el.setPointerCapture(e.pointerId);focusRow=null;seek(ms(e));const r=D.rows[cur];r&&els.get(r.id)?.scrollIntoView({block:'center'})}
 el.onpointermove=e=>{const t=ms(e);tip.hidden=false;tip.style.left=t/D.ms*100+'%';const r=D.rows.find(r=>r.s<=t&&r.e>=t);tip.textContent=clock(t)+(r?' '+nameOf(r.spk):'');if(e.buttons)seek(t)}
 el.onpointerleave=()=>tip.hidden=true;el.onkeydown=e=>{if(e.key=='ArrowLeft'||e.key=='ArrowRight'){e.preventDefault();if(!e.altKey)skip(e.key=='ArrowLeft'?-3:3)}}
 new ResizeObserver(()=>V.draw?.()).observe(el)}

addEventListener('keydown',e=>{if(e.key=='Escape'&&closeMenu()){menu.back?.focus?.();return}
 if((e.ctrlKey&&(e.key=='r'||e.key=='p'))||e.key=='F5')return e.preventDefault()
 if(!D||$('dialog'))return;const typing=e.target.closest('input,select,[contenteditable]'),k=e.key.toLowerCase()
 if((e.ctrlKey&&e.code=='Space')||(e.code=='Space'&&!typing&&!e.target.closest('button'))){e.preventDefault();toggle()}
 else if(e.altKey&&!e.ctrlKey&&/^Digit[1-9]$/.test(e.code)){const p=target(),i=e.code[5]-1;if(p){e.preventDefault();if(D.speakers[i])give(p,i,e.shiftKey);else toast(`There is no speaker ${i+1}`)}}
 else if(e.altKey&&(k=='arrowleft'||k=='arrowright')){e.preventDefault();skip(k=='arrowleft'?-3:3)}
 else if(e.ctrlKey&&k=='enter'){e.preventDefault();document.activeElement.blur();const r=D.rows.find(r=>r.id==focusRow&&due(r));r?right(r):onward(nextDue())}
 else if(e.ctrlKey&&k=='i'){e.preventDefault();unheard()}
 else if(e.ctrlKey&&k=='f'){e.preventDefault();find()}
 else if(e.ctrlKey&&k=='s'){e.preventDefault();D.word?saveWord():exportMenu($('.top .main'))}
 else if(e.ctrlKey&&!typing&&(k=='z'||k=='y')){e.preventDefault();k=='z'&&!e.shiftKey?step(undo,redo):step(redo,undo)}})
api('job').then(j=>j.state=='running'?working():home()).catch(e=>{root.textContent=e.message})
