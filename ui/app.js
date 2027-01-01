'use strict'
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)]
const root=$('#app'),audio=$('#audio'),INAUDIBLE='[inaudible]',OVER='[overtalk]'
const ICON={
 page:'<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h4"/>',wave:'<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10v4"/>',
 back:'<path d="M15 5l-7 7 7 7"/>',on:'<path d="M9 5l7 7-7 7"/>',down:'<path d="M6 9l6 6 6-6"/>',undo:'<path d="M4 10h10a5 5 0 010 10h-3M8 5l-5 5 5 5"/>',redo:'<path d="M20 10H10a5 5 0 000 10h3M16 5l5 5-5 5"/>',
 find:'<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>',more:'<circle cx="5" cy="12" r=".8"/><circle cx="12" cy="12" r=".8"/><circle cx="19" cy="12" r=".8"/>',two:'<rect x="2.5" y="5" width="8" height="6" rx="1"/><rect x="13.5" y="13" width="8" height="6" rx="1"/><path d="M6.5 11v5h7"/>',foot:'<path d="M3 17h18M4 17l3-9h10l3 9M9.5 8v9M14.5 8v9"/>',gear:'<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
 play:'<path d="M7 4.5v15l12-7.5z"/>',pause:'<path d="M7 5h3.6v14H7zM13.4 5H17v14h-3.6z"/>',b3:'<path d="M4 5v5h5M4.5 10a8 8 0 112 8"/>',f3:'<path d="M20 5v5h-5M19.5 10a8 8 0 10-2 8"/>',ok:'<path d="M5 12.5l4.5 4.5L19 7.5"/>',x:'<path d="M6 6l12 12M18 6L6 18"/>',bin:'<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>',ear:'<path d="M4 9v6h4l5 4V5L8 9zM16.5 9a4 4 0 010 6M19 6.5a8 8 0 010 11"/>'}
const ico=n=>{const t=document.createElement('template');t.innerHTML=`<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[n]}</svg>`;return t.content.firstChild}
// h('button.main',{onclick},'text',node) builds elements; text is never parsed as HTML.
function h(tag,...kids){const[n,...c]=tag.split('.'),e=document.createElement(n||'div');if(c.length)e.className=c.join(' ')
 if(kids[0]&&typeof kids[0]=='object'&&!kids[0].nodeType&&!Array.isArray(kids[0]))for(const[k,v]of Object.entries(kids.shift())){if(v==null||v===false)continue;if(k.startsWith('on'))e[k]=v;else if(k=='style')e.style.cssText=v;else if(k in e&&!k.startsWith('aria')&&typeof v!='string')e[k]=v;else e.setAttribute(k,v===true?'':v)}
 for(const k of kids.flat(9))if(k!=null&&k!==false)e.append(k);return e}
async function api(what,body={}){let r;try{r=await(await fetch('/api/'+what,{method:'POST',body:JSON.stringify(body)})).json()}catch{throw Error('Verbatim could not finish that. Try again.')}if(r&&r.error)throw Object.assign(Error(r.error),{lost:!!r.lost});return r}
const clock=ms=>{const s=Math.max(0,Math.floor(ms/1000)),p=n=>String(n).padStart(2,'0');return s>=3600?`${Math.floor(s/3600)}:${p(Math.floor(s/60)%60)}:${p(s%60)}`:`${Math.floor(s/60)}:${p(s%60)}`}
const count=(n,one,many=one+'s')=>`${n} ${n==1?one:many}`
const away=()=>!!S.local?.using // another laptop does the work
let S={},people=0,lang='en'

function toast(msg,label,fn){const t=$('#toast');clearTimeout(t.k);t.replaceChildren(h('div',msg,label&&h('button',{onclick(){t.replaceChildren();fn()}},label)));t.k=setTimeout(()=>t.replaceChildren(),label?7000:3200)}
const fill=(d,...kids)=>d.replaceChildren(...kids.flat(9).filter(k=>k!=null&&k!==false))
function box(cls,...kids){const d=h('dialog'+cls,...kids);document.body.append(d);d.onclose=()=>d.remove();d.onclick=e=>{if(e.target==d)d.close()};d.showModal();return d}
function fail(e,title='That did not work'){const m=String(e.message||e);box('.small',h('h2',title),h('p',m),h('.end',h('button.main',{autofocus:true,onclick(e){e.target.closest('dialog').close()}},'Close')))}
function confirmBox(title,text,yes){return new Promise(r=>{let v=false;const d=box('.small',h('h2',title),h('p',text),h('.end',h('button.line',{onclick:()=>d.close()},'Cancel'),h('button.main',{onclick(){v=true;d.close()}},yes)));d.addEventListener('close',()=>r(v))})}
function menu(at,items){closeMenu();const m=h('.menu',{role:'menu'},items);document.body.append(m);const r=at.getBoundingClientRect?at.getBoundingClientRect():at,w=m.offsetWidth,H=m.offsetHeight
 m.style.left=Math.max(8,Math.min(innerWidth-w-8,r.left))+'px';m.style.top=(r.bottom+6+H>innerHeight-8?Math.max(8,r.top-H-6):r.bottom+6)+'px'
 menu.back=document.activeElement;$('button',m)?.focus();return m}
function closeMenu(){const m=$('.menu');if(m){m.remove();if(D?.rows?.some(bare))blank.sweep();return true}}
addEventListener('mousedown',e=>{if(!e.target.closest('.menu'))closeMenu()},true)
function theme(){const t=S.settings?.theme||'system';document.documentElement.dataset.theme=t=='system'?(matchMedia('(prefers-color-scheme:dark)').matches?'dark':'light'):t;V.draw?.()}
matchMedia('(prefers-color-scheme:dark)').addEventListener('change',()=>theme())

/* ---------- Home ---------- */
const LANGS=[['en','English'],['ml','Malayalam'],['hi','Hindi'],['ta','Tamil'],['kn','Kannada'],['ar','Arabic'],['es','Spanish'],['fr','French'],['de','German'],['it','Italian'],['pt','Portuguese'],['zh','Chinese'],['ja','Japanese'],['ko','Korean'],['auto','Detect it for me']]
function seg(opts,val,set,label){const g=h('.seg',{role:'radiogroup','aria-label':label});for(const[v,t]of opts)g.append(h('button',{role:'radio','aria-checked':String(v==val),onclick(){$$('button',g).forEach(b=>b.setAttribute('aria-checked',String(b==this)));set(v)}},t));return g}
// The real recording, small: a bar for every moment somebody speaks, on that person's lane, as high as
// they say much. What lies behind `at` (0 to 1) is in full colour. Ticks are corrections that are left.
function strip(shape,cls,at=1,ticks=true){const[who,much,left]=(shape||'').split('|'),n=who?.length||0,e=document.createElementNS('http://www.w3.org/2000/svg','svg');e.setAttribute('class','strip '+cls);e.setAttribute('viewBox','0 0 '+Math.max(1,n)*4+' 100');e.setAttribute('preserveAspectRatio','none');e.setAttribute('aria-hidden','true');if(!n)return e
 const k=Math.min(8,1+Math.max(0,...[...who].map(c=>c=='.'?0:parseInt(c,36)))),top=ticks?13:2,lh=(98-top)/k;let s='';for(let i=0;i<k;i++)s+=`<rect class="base" x="0" y="${top+lh*(i+.5)-.5}" width="${n*4}" height="1"/>`
 for(let i=0;i<n;i++){if(who[i]!='.'){const p=parseInt(who[i],36),H=lh*(.16+.8*much[i]/9);s+=`<rect x="${i*4}" y="${top+lh*(p%k+.5)-H/2}" width="2.6" height="${H}" fill="var(--s${p%8})"${i/n>=at?' opacity=".34"':''}/>`}if(ticks&&left[i]!='.')s+=`<rect x="${i*4-.7}" y="0" width="4" height="7" style="fill:color-mix(in srgb,var(--k-${{w:'word',p:'who',s:'stop',m:'miss'}[left[i]]}) 78%,var(--ink))"/>`}
 e.innerHTML=s;return e}
// "Today 14:20", "Yesterday", "3 March"
const when_=s=>{const d=new Date(s*1000),n=new Date,day=x=>new Date(x.getFullYear(),x.getMonth(),x.getDate()).getTime(),k=Math.round((day(n)-day(d))/864e5);return k<=0?'Today '+d.toLocaleTimeString([],{hour:'numeric',minute:'2-digit'}):k==1?'Yesterday':d.toLocaleDateString([],{day:'numeric',month:'long',...(d.getFullYear()!=n.getFullYear()?{year:'numeric'}:{})})}
async function home(){leave();clearInterval(home.k);const n=home.n=(home.n||0)+1
 // what was just left is written down first, so that it is shown here
 await Promise.race([Promise.allSettled([seat.on,save.all]),new Promise(r=>setTimeout(r,1200))]);S=await api('state');lang=S.settings.language;theme()
 if(S.offline)home.k=setInterval(async()=>{if(!$('.home'))return clearInterval(home.k);const s=await api('state').catch(()=>null);if(s&&!s.offline&&$('.home')&&!$('dialog')){home();toast(`${s.local.server} is connected again`)}},3000)
 if(!S.offline&&S.models.some(m=>m.required&&m.state!='ready'))return setup()
 const choose=async()=>{const r=await api('pick').catch(fail);if(r?.path)begin(r.path)}
 const left=m=>m.review?h('span.due',`${m.review.toLocaleString()} to check`):m.total?h('span.fine',ico('ok'),'All checked'):null
 const row=m=>h('.item',h('button.go',{onclick:()=>open(m.id)},h('span.tile'+(m.word?'.page':''),ico(m.word?'page':'wave')),h('span.what',h('b.cut',m.name),h('small',`${clock(m.ms)}, ${count(m.speakers,'speaker')}`)),strip(m.shape,'mini',1,false),h('small.whens',when_(m.updated)),h('span.state',left(m))),
  h('button.bare.icon',{'aria-label':'Delete transcript of '+m.name,title:'Delete transcript',async onclick(){if(await confirmBox('Delete this transcript?',`“${m.name}” and your edits to it will be deleted. The recording itself is not touched.`,'Delete')){await api('delete',{id:m.id}).catch(fail);home()}}},ico('bin')))
 // The one worked on last, with the place where it was left.
 const spot=await api('seat',{id:'',of:S.recent.map(m=>[m.id,m.updated])}).catch(()=>null),last=S.recent.find(m=>m.id==spot?.id)||S.recent[0],done=last&&last.total>0&&!last.review,at=!done&&spot?.ms>0?Math.min(1,spot.ms/last.ms):0
 const hero=last?h('section.last',h('button.go2',{onclick:()=>open(last.id),'aria-label':'Go on with '+last.name},h('span.lead',h('span.names',h('h1.cut',last.name),h('p',at?`You stopped at ${clock(spot.ms)} of ${clock(last.ms)}. `:`${clock(last.ms)}, ${count(last.speakers,'speaker')}. `,last.review?h('b',`${last.review.toLocaleString()} left to check.`):last.total?'Everything is checked.':null)),h('span.main.big.on',!done&&(at||last.review<last.total)?'Continue':'Open')),
   last.shape?h('span.tape',strip(last.shape,'',at||1),at?h('i.head',{style:`left:${at*100}%`}):null):null))
  :h('section.last.hello',h('h1','Check a transcript against its recording'),h('p','Give Verbatim both files. It corrects small mistakes, asks you about the rest and makes a Word file.'))
 if(!away())busyNow.q=await api('now').catch(()=>null)||busyNow.q;if(!fresh.u)fresh.u=await api('update').catch(()=>null)
 if(n!=home.n||D)return
 root.replaceChildren(h('main.home',h('header.bar',h('.brand',h('i',h('b')),'Verbatim'),h('button.bare.lanb',{onclick:lanBox},ico('two'),away()?S.local.server:S.local.sharing?'Shared':'Two laptops'),h('button.bare',{onclick:pedalBox},ico('foot'),'Foot pedal'),h('button.bare',{onclick:settings},ico('gear'),'Settings')),
  h('.notes',h('.newver',{hidden:true}),h('.nowbox',{hidden:true}),away()&&!S.offline&&S.version!=S.mine&&h('.nowcard.away',{role:'status'},h('b.now-t','The two laptops have different versions'),h('p',`This one has ${S.mine}, ${S.local.server} has ${S.version||'an older one'}. Open Verbatim once more on the older one, so that it updates itself.`)),S.offline&&h('.nowcard.away',{role:'status'},h('b.now-t',`${S.offline} is not connected`),h('p','You can go on with every transcript in the list, and save. Only new ones need it: switch it on, open Verbatim there, and plug in the cable or use the same Wi-Fi.')),h('.later')),
  hero,
  h('section.new',h('button.main.big.check',{onclick:()=>proofBox()},ico('page'),'Check a transcript'),h('button.line.big.write',{onclick:choose},ico('wave'),'Write a new one'),
   h('.opts',h('div',h('.lab','How many people speak?'),seg([[0,'Not sure'],...[1,2,3,4,5,6].map(n=>[n,n])],people,v=>people=v,'How many people speak?')),
    h('div',h('label',{for:'lang'},'Language'),h('select',{id:'lang',onchange(){lang=S.settings.language=this.value;api('settings',S.settings)}},LANGS.map(([v,t])=>h('option',{value:v,selected:v==lang},t)))))),
  h('section.past',h('header',h('h2','Your transcripts'),h('p',away()?`Drop a file anywhere to begin. ${S.local.server} does the work, and nothing leaves your two laptops.`:'Drop a file anywhere to begin. Nothing leaves this computer.')),h('.list',S.recent.length?S.recent.map(row):h('.none',h('p','Finished transcripts are kept here. To see how it works first, use the short conversation that comes with Verbatim.'),h('button.line',{onclick:()=>begin(null)},'Try the practice conversation'))))));later();if(!away())busyNow.paint();fresh.draw();fresh.look()}
/* New versions. Each laptop looks for its own and fetches it behind everything else. */
const fresh={u:null,
 async look(){if(!$('.newver'))return;const u=await api('update').catch(()=>null);if(u){fresh.u=u;fresh.draw()}},
 draw(){const b=$('.newver'),u=fresh.u;if(!b||!u)return;const s=u.is;b.hidden=s.state!='ready';if(b.hidden||fresh.shown==b)return;fresh.shown=b
  fill(b,h('.nowcard.rest',{role:'status'},h('b.now-t',`Version ${s.version} is ready`),h('p',s.problem?`${s.problem} Try it here. Your transcripts and settings stay.`:'It installs by itself the next time you open Verbatim. Your transcripts and settings stay.'),h('.two',h('button.main',{onclick(){fresh.now(this)}},'Update now'),s.notes?h('button.bare',{onclick(){box('.small',h('h2',`New in ${s.version}`),h('p',s.notes),h('.end',h('button.main',{autofocus:true,onclick(e){e.target.closest('dialog').close()}},'Close')))}},"What's new"):null)))},
 async now(b){b.disabled=true;b.textContent='Closing…';try{await save.now();await api('update-now')}catch(e){b.disabled=false;b.textContent='Update now';fail(e,'The update cannot start now')}},
 say(u){const s=u.is;return !u.can?'This copy was not installed with the installer, so it cannot update itself.':s.state=='asking'?'Looking…':s.state=='getting'?`Getting version ${s.version}: ${Math.floor(s.done/Math.max(1,s.total)*100)}%`:s.state=='ready'?`Version ${s.version} is ready. It installs the next time you open Verbatim.`:s.state=='problem'?s.problem:s.state=='current'?'This is the newest version.':u.auto?'Not looked yet.':'Turned off.'},
 row(){const e=h('.set'),draw=u=>{const busy=/asking|getting/.test(u.is.state);fill(e,h('div',h('b',`Updates: version ${u.version}`),h('small',{role:'status'},fresh.say(u)),u.can?h('label.tick',h('input',{type:'checkbox',checked:u.auto,async onchange(){await api('update-auto',{on:this.checked}).catch(fail);if(!this.checked){const b=$('.newver');if(b){b.hidden=true;fresh.shown=null}}go()}}),'Look for updates when Verbatim starts'):null),u.can?u.is.state=='ready'?h('button.main',{onclick(){fresh.now(this)}},'Update now'):h('button.line',{disabled:busy,onclick(){this.disabled=true;api('update-look').catch(()=>{});setTimeout(go,300)}},'Look now'):null)},
  go=async()=>{const u=await api('update').catch(()=>null);if(!u)return;draw(u);if(e.isConnected&&/asking|getting/.test(u.is.state))setTimeout(go,700)};go();return e}}
setInterval(()=>fresh.look(),5000)
// What this laptop is busy with, also when the other laptop asked for it.
const busyNow={q:null,t:0,
 async look(){if(away()||!$('.nowbox'))return;const q=await api('now').catch(()=>null);if(!q)return;const was=busyNow.q;busyNow.q=q;busyNow.paint()
  if(was?.job.state=='running'&&q.job.state!='running'&&$('.home')&&!$('dialog'))home()},
 card(){const q=busyNow.q;if(!q)return null;const j=q.job,f=q.incoming,d=q.deep,row=(title,name,line,p)=>h('.nowcard',{role:'status'},h('b.now-t',title),h('p.cut',name),h('i.meter'+(p==null?'.busy':''),p==null?{}:{style:`--p:${p*100}%`}),h('p.num.now-l',line))
  if(f)return row(`Receiving from ${f.by}`,f.name,`${gb(f.done)} of ${gb(f.total)}`,f.done/f.total)
  if(j.state=='running'){const s=(j.steps||[]).find(x=>x.state=='on'),t=s&&stepTime(s);return row(j.by?`Working for ${j.by}`:'Working',j.name,[h('b.now-all',allTime(j)),h('span',`Now: ${STEPS[j.stage]||'Getting ready'}${j.p>0?` ${Math.floor(j.p*100)}%`:''}${t?', '+t:''}`)],j.left!=null?j.gone/(j.gone+j.left):null)}
  if(d){const n=d.total-d.left,go=d.total&&/^deep/.test(d.stage);return row('Deep check, people talking at once',d.name||'',go?`${n} of ${d.total} places${d.eta!=null?', '+deep.left(d.eta):''}`:'Getting ready',go?n/d.total:null)}
  if(j.by&&j.n)return h('.nowcard.rest',{role:'status'},h('b.now-t',j.state=='done'?`Finished for ${j.by}`:j.state=='cancelled'?`${j.by} stopped it`:`It did not work. ${j.by} sees why.`),h('p.cut',j.name))
  return null},
 paint(){for(const b of $$('.nowbox')){const c=busyNow.card()||(b.dataset.idle?h('.nowcard.rest',h('b.now-t','Nothing to do right now'),h('p',b.dataset.idle)):null);b.hidden=!c;fill(b,c)}}}
setInterval(()=>busyNow.look(),1000)
// Optional files may still be on their way after the first page opens.
function later(){clearInterval(watch);const draw=()=>{const b=$('.home .later');if(!b)return clearInterval(watch);const f=S.fetch;fill(b,f.running||f.problem?h('.hint',h('b',f.running?'Getting the optional files':'The optional files are not complete'),fetchBar(draw)):null);if(!f.running&&!f.problem)clearInterval(watch)};draw();if(S.fetch.running||S.fetch.problem)watchFiles(draw)}
async function begin(path,again,of){try{const r=path||of?await sent(api('start',{path:path||undefined,of,speakers:people,language:lang,again})):await api('sample')
  if(r.open)return open(r.open);if(r.setup)return setup();working()}catch(e){if(e.message!='stopped')fail(e,'This recording could not be started')}}
window.dragging=on=>{$('#drop').hidden=!on||!!$('.work,dialog');$('.slots')?.classList.toggle('over',!!on)}
window.dropped=p=>{$('#drop').hidden=true;$('.slots')?.classList.remove('over');if($('.work')||!p.length)return;if(proofBox.on)return proofBox.on(p);if($('dialog'))return;save.now();const text=p.find(x=>/\.(docx?|txt)$/i.test(x));if(text)return proofBox({word:text,path:p.find(x=>x!=text)});begin(p[0]);if(p.length>1)toast('One recording at a time. Starting with the first.')}

/* ---------- First run and settings ---------- */
const gb=b=>b>=1e9?(b/1e9).toFixed(1)+' GB':Math.max(1,Math.round(b/1e6))+' MB'
const missing=(need)=>S.models.filter(m=>m.state!='ready'&&(!need||m.required))
function fileRow(m){const f=S.fetch||{},on=f.running&&f.key==m.key&&m.state!='checking',b=m.state=='ready'?h('.ready',ico('ok'),'Ready'):m.state=='checking'||m.state=='found'?h('span.soft','Checking the file…'):on?h('span.num',`${Math.floor(f.done/f.total*100)}%`):h('span.soft',f.running?'Waiting':'Not downloaded')
 return h('.set',h('div',h('b',m.title,m.required?'':' (optional)'),h('small',m.state=='bad'?'The file is damaged. Download it again.':`${m.about} ${m.size}`),on?h('i.meter',{style:`--p:${f.done/f.total*100}%`}):null),b)}
// What is being downloaded, how much is left, and for how long.
function fetchBar(redraw){const f=S.fetch||{},miss=missing(),go=all=>async()=>{await api('fetch',{all}).catch(fail);S=await api('state');redraw()}
 if(f.running){const left=f.total-f.done+f.rest,s=f.speed>2e4?left/f.speed:0;return h('.fetch',h('p',f.key?`${gb(left)} left${s?', '+deep.left(s):''}`:'Looking for files that are already here…',f.speed>2e4?h('span.soft',`  ${gb(f.speed)} per second`):null),h('button.line',{async onclick(){this.disabled=true;await api('fetch-stop').catch(fail);setTimeout(async()=>{S=await api('state');redraw()},700)}},'Pause'))}
 if(!miss.length)return null;const some=missing(true),sum=l=>gb(l.reduce((a,m)=>a+m.bytes,0))
 return h('.fetch',h('p',f.problem||'They come from huggingface.co.'),h('div.two',some.length&&some.length<miss.length?h('button.line',{onclick:go(false)},`Only the needed ones (${sum(some)})`):null,h('button.main',{onclick:go(true)},`${f.problem?'Try again':'Download'} (${sum(miss)})`)))}
let watch
function watchFiles(redraw){clearInterval(watch);watch=setInterval(async()=>{const s=await api('state').catch(()=>null);if(!s)return
 if(s.models.some(m=>m.state=='found')&&!s.fetch.running&&!watch.busy){watch.busy=1;api('collect').finally(()=>watch.busy=0)}
 const k=x=>JSON.stringify([x.models,x.gpu,!!x.deep_blocked,x.fetch]);if(k(s)!=k(S)){S=s;redraw()}},1000)}
function setup(){const draw=()=>{const go=!missing(true).length
  root.replaceChildren(h('main.setup',h('div',h('h1',go&&!missing().length?'Ready':'Getting the speech files'),h('p.soft',{style:'max-width:60ch'},'Verbatim needs these files once. After that it works without the internet, and your recordings never leave this computer.'),h('.slot'),away()?null:h('p.soft.alt','Will another laptop do the work? Then this one needs none of these files. ',h('button.link',{async onclick(){if(S.fetch.running)await api('fetch-stop').catch(()=>{});lanBox('use')}},'Use another laptop')),S.models.map(fileRow),h('.end',{style:'display:flex;justify-content:flex-end;align-items:center;gap:14px;margin-top:22px'},go&&missing().length?h('span.soft','The optional files carry on in the background.'):null,h('button.main',{disabled:!go,onclick(){clearInterval(watch);home()}},'Start')))));const b=fetchBar(draw);if(b)$('.slot').replaceWith(b)}
 draw();watchFiles(draw);if(S.first&&!setup.once&&!S.fetch.running){setup.once=1;api('fetch',{all:true}).catch(fail)}}
// Several parts at once on the graphics card: what came out when both ways were compared there.
const secs=n=>n<20?n.toFixed(1)+' s':Math.round(n)+' s'
const faster=()=>{const w=S.fast?.was;if(!w)return'Reads eight parts of a recording at once. The start of the first recording is read both ways, and this is only used if every word and time is the same.'
 if(w.near==null)return w.of?`Not used on this card: ${w.of-w.same} of ${w.of} parts were not exactly the same. Transcripts are made the usual way.`:'Not used on this card, because it did not run there. Transcripts are made the usual way.'
 return`On. All ${w.of} parts came out exactly the same, in ${secs(w.new)} instead of ${secs(w.old)}${w.new<w.old?` (${Math.round((1-w.new/w.old)*100)}% less time)`:''}.`}
function speedBox(){const w=S.fast?.was||{},ok=w.near!=null,d=box('.speed',h('div'));const bar=(t,n)=>h('.spd',h('span',t),h('i',{style:`--p:${n/Math.max(w.old,w.new,.1)*100}%`}),h('b.num',secs(n)))
 fill(d,h('h2',ok?w.new<w.old?`${Math.round((1-w.new/w.old)*100)}% less time for writing the words`:'Not faster on this card':'The usual way stays on'),w.of&&w.new?h('.sps',bar('One part at a time',w.old),bar('Eight at once',w.new)):null,
  h('p',ok?`All ${w.of} parts came out the same, every word and every time. ${w.new<w.old?'New recordings are read this way.':''}`:faster()),h('.end',h('button.main',{onclick:()=>d.close()},'Done')))}
async function speedTest(){try{await api('speed');working()}catch(e){fail(e)}}
function settings(){const s=S.settings,put=()=>api('settings',s).catch(fail);const d=box('',h('div')),upd=fresh.row()
 const draw=()=>{const y=d.scrollTop;fill(d,h('h2','Settings'),away()&&h('p',`These are for ${S.local.server}, which does the work.`),
  h('.set',h('div',h('b','Second listen'),h('small','Reads everything twice and marks words that change, and listens again where a voice was heard but nothing was written. Takes longer.')),h('input',{type:'checkbox','aria-label':'Second listen',checked:s.check,onchange(){s.check=this.checked;put()}})),
  h('.set'+(S.deep_blocked?'.off':''),h('div',h('b','Deep check for people talking at once'),h('small',S.deep_blocked||'Runs after each transcript and listens again where voices overlap. On the processor this can take longer than the recording itself.')),(g=>{if(S.deep_blocked)$$('button',g).slice(1).forEach(b=>b.disabled=true);return g})(seg([['off','Off'],['overlaps','Overlaps only'],['all','Whole recording']],s.deep,v=>{s.deep=v;put()},'Deep check'))),
  S.deep_gpu_here&&h('label.set'+(S.deep_blocked||s.deep=='off'?'.off':''),h('div',h('b','Run the deep check on the graphics card'),h('small','Much faster. Needs a separate card with 3 GB free. If the card is full or fails, the processor carries on.')),h('input',{type:'checkbox',checked:s.deep_gpu,onchange(){s.deep_gpu=this.checked;put()}})),
  h('.set',h('div',h('b','Use the graphics card'),h('small',S.gpu=='ready'?'Faster, with a separate card such as NVIDIA. Turn it off if transcribing fails.':S.gpu=='found'?'The package is in Downloads, ready to install.':'Optional, for speed. On the page that opens, pick the file with “vulkan” and “win_amd64.whl” in its name.')),S.gpu=='ready'?h('input',{type:'checkbox','aria-label':'Use the graphics card',checked:s.gpu,onchange(){s.gpu=this.checked;put()}}):away()?h('span.soft','Set this up there'):S.gpu=='found'?h('button.line',{async onclick(){this.disabled=true;try{S=await api('install-gpu');draw();toast('Graphics card engine installed')}catch(e){fail(e);this.disabled=false}}},'Install'):h('button.line',{onclick:()=>api('get-model',{id:'gpu'})},'Open page')),
  S.gpu=='ready'&&S.fast?.here&&h('.set.fastway'+(s.gpu?'':'.off'),h('div',h('b','Faster writing on the graphics card'),h('small',faster())),h('button.line',{disabled:!s.gpu,onclick(){d.close();speedTest()}},'Speed test')),
  h('label.set',h('div',h('b','UK spelling'),h('small','Colour, centre, realise. Names keep their spelling.')),h('input',{type:'checkbox',checked:s.uk,onchange(){s.uk=this.checked;put()}})),
  h('.set',h('div',h('b','File types'),h('small','How each kind of file writes what cannot be heard.')),h('button.line',{onclick(){d.close();typeBox()}},'Edit')),
  h('.set',h('div',h('b','Shortcuts for typing'),h('small',Object.keys(short.list).length?`${count(Object.keys(short.list).length,'shortcut')} on this laptop. Type one and press Space.`:'Such as “db” and Space for a longer text. They can come from Word.')),h('button.line',{onclick(){d.close();shortBox()}},'Edit')),
  h('.set',h('div',h('b','Paragraph mark ¶'),h('small','Its size and colour in a transcript.')),h('button.line',{onclick(){d.close();pen.box()}},'Change')),
  h('.set',h('div',h('b','Foot pedal'),h('small',pedals().play?'Set up on this laptop.':'Play, rewind and forward with your foot.')),h('button.line',{onclick(){d.close();pedalBox()}},'Set up')),
  upd,
  h('.set',h('div',h('b','Appearance')),seg([['system','Match Windows'],['light','Light'],['dark','Dark']],s.theme,v=>{s.theme=v;put();theme()},'Appearance')),
  h('h2',{style:'margin-top:22px;font-size:18px'},'Speech files'),fetchBar(draw),
  ...S.models.map(fileRow),
  h('p',{style:'margin-top:18px;font-size:14px'},'Recordings are never uploaded. The internet is used only for the speech files above and for updates of Verbatim. Transcripts are saved on this computer, locked to your Windows account. Speech models: Cohere Transcribe 2, NVIDIA Nemotron 3, OpenAI Whisper, WeSpeaker, and DiCoW by BUT Speech@FIT (CC BY 4.0, converted by Synapsr).'),
  h('.end',h('button.main',{onclick:()=>d.close()},'Done')));d.scrollTop=y}
 draw();watchFiles(()=>d.isConnected&&draw())}

/* ---------- Working ---------- */
const STEPS={speed:'Reading the test recording both ways',sound:'Reading the sound',words:'Writing the words',speakers:'Telling the voices apart',check:'Listening again to unclear moments',voices:'Comparing the voices',match:'Comparing with the transcript',second:'Listening again where they differ'}
// Times are rounded: an estimate to the second would be a lie.
const span=s=>{if(s<50)return Math.max(5,Math.ceil(s/10)*10)+' s';const m=Math.round(s/60);return m<60?m+' min':`${Math.floor(m/60)} h ${m%60} min`}
const ends=s=>new Date(Date.now()+s*1000).toLocaleTimeString([],{hour:'numeric',minute:'2-digit'})
const stepTime=s=>s.secs==null?'':s.state=='done'?(s.secs<2?'':'took '+span(s.secs)):s.state=='on'?(s.secs<15?'almost done':`about ${span(s.secs)} left`):s.secs<5?'a few seconds':'about '+span(s.secs)
const allTime=j=>j.left==null?'Working out how long this takes…':j.left<20?'Almost done':`About ${span(j.left)} left`
let poll
function working(){clearInterval(poll);const ol=h('ol.steps'),live=h('.live',{tabindex:'0','aria-label':'Transcript so far'},h('p.soft.empty',ico('wave'),'The words appear here as they are written.')),title=h('h1.name'),lead=h('p.soft'),all=h('.eta',{role:'status'})
 root.replaceChildren(h('main.work',h('section',title,lead,all,ol,h('button.line',{onclick(){this.disabled=true;this.textContent='Stopping…';api('cancel')}},'Cancel')),live))
 let n=0,seen=['sound']
 const tick=async()=>{const j=await api('job').catch(()=>null);if(!j||!$('.work'))return
  title.textContent=j.name;lead.textContent=j.kind=='speed'?'A made-up recording is read the usual way and the faster way. This takes a minute or two.':j.note?j.note:j.kind=='speakers'?'Working out who said what. Your words stay as they are.':'You can use other programs while this runs.'
  const order=j.kind=='speed'?['speed']:j.kind=='speakers'?['sound','speakers']:j.kind=='proof'?[...seen.filter(x=>x!='match'&&x!='second'),...(j.stage=='match'||j.stage=='second'?[]:[j.stage].filter(x=>!seen.includes(x))),'match','second']:['sound','words','speakers'];if(!seen.includes(j.stage))seen.push(j.stage);if(j.kind!='speed')for(const s of seen)if(!order.includes(s))order.push(s)
  const plan=j.steps?.length?j.steps:null,l=plan?plan.map(s=>[s.name,s.state,stepTime(s)]):(at=>order.map((s,i)=>[s,i<at?'done':i==at?'on':'next','']))(order.indexOf(j.stage))
  ol.replaceChildren(...l.map(([s,k,t])=>h('li'+(k=='done'?'.ok':k=='on'?'.on':''),k=='done'?ico('ok'):h('span.dot'),h('span',STEPS[s]||'Working',t&&h('small',t)),h('span.num',k=='on'&&j.p>0?Math.round(j.p*100)+'%':''))))
  fill(all,plan&&[h('b',allTime(j)),h('i.meter'+(j.left==null?'.busy':''),j.left==null?{}:{style:`--p:${j.gone/(j.gone+j.left)*100}%`}),h('p.soft',j.left!=null&&j.left>=60?`Ready at about ${ends(j.left)}. Running for ${span(j.gone)}.`:`Running for ${span(j.gone)}.`)])
  if(j.text.length<n){n=0;live.replaceChildren()}
  if(j.text.length>n){if(!n)live.replaceChildren();const end=live.scrollHeight-live.scrollTop-live.clientHeight<80;for(const t of j.text.slice(n))if(t.text)live.append(h('p',t.text));n=j.text.length;if(end)live.scrollTop=1e9}
  if(j.kind=='speed'&&!live.dataset.k){live.dataset.k=1;live.replaceChildren(h('p.soft','The result is shown here. Your transcripts are not touched.'))}
  if(j.kind=='speakers'&&!n&&!live.dataset.k){live.dataset.k=1;live.replaceChildren(h('p.soft','Your transcript opens again when this finishes.'))}
  if(j.state!='running'){clearInterval(poll);if(j.kind=='speed'){await home();return j.state=='error'?fail(j.problem,'The speed test did not finish'):j.state=='done'?speedBox():null}if(j.state=='done')return open(j.id,true);if(j.kind=='speakers')await open(j.id);else await home();if(j.state=='error')fail(j.problem,j.kind=='speakers'?'The speakers could not be checked':j.kind=='proof'?'The transcript could not be checked':'This recording could not be transcribed')}}
 poll=setInterval(tick,350);tick()}

/* ---------- Review ---------- */
const V={doc:null}
let D,undo=[],redo=[],els=new Map,focusRow=null,stopAt=null,peaks=null,cur=-1,curW=-1
const WHY={ask:'The transcript and the recording differ here.',new:'Possible missing line: this is on the recording but not in the transcript.',deep:'Found by the deep check, where people talk at the same time. Listen and confirm.',gap:'A voice is heard here, but the words are unclear. Listen and type what you hear.',recovered:'Added by the second listen. Check the words are really there.',overlap:'People talk over each other here. Check the words and the speaker.',speaker:'It is not certain who says this. Check the speaker.',words:'The underlined words are uncertain. Listen and correct them.'}
const due=r=>!r.done&&r.flags.length>0
/* The kinds of corrections: the words, words that may be missing, the speaker, and full stops. `only` is the kind on show. */
const KINDS=[['all','All'],['word','Words'],['miss','Missing words'],['who','Speakers'],['stop','Full stops']]
let only='all'
const WHO=f=>f=='speaker'||f=='overlap'
// The line itself is in doubt, apart from places inside it.
const whole=r=>due(r)&&(r.flags.some(f=>f!='ask')||!openAll(r))
const kinds=(r,a)=>{if(a)return[a.kind=='who'?'who':a.kind=='stop'?'stop':a.gone||!a.n&&!a.done?'miss':'word'];const f=r.flags.filter(f=>f!='ask'),l=[];if(f.includes('new'))l.push('miss');else if(!f.length||f.some(f=>!WHO(f)))l.push('word');if(f.some(WHO))l.push('who');return l}
const shown=(r,a)=>only=='all'||kinds(r,a).includes(only)
const openOnes=r=>{if(!due(r))return[];const l=(r.alts||[]).filter(a=>isOpen(r,a)).map(a=>({r,a}));if(whole(r))l.push({r,a:null});return l}
const todo=r=>openOnes(r).filter(x=>shown(r,x.a))
const tint=(r,a)=>{const k=kinds(r,a);return'.k-'+(only!='all'&&k.includes(only)?only:k[0])}
const tintOf=r=>{const x=todo(r)[0];return x?tint(r,x.a):''}
const col=i=>`--c:var(--s${((i%8)+8)%8})`
const nameOf=i=>D.speakers[i]?.name||'Unknown'
function leave(){if(D)seat();seat.put();seat.at=null;typed=view=live=kept=null;form='';late=[];$('.find')?.stop?.();fixes.on=null;clearInterval(deep.k);film.close();$('.pill')?.remove();$('#toast').replaceChildren();clearInterval(poll);clearInterval(watch);save.all=save.now();audio.pause();audio.removeAttribute('src');audio.load();D=V.doc=null;V.draw=null;closeMenu()}
async function open(id,fresh){try{leave();S=await api('state');const d=await api('open',{id,take:!!fresh});d.rows=d.rows.filter(r=>!bare(r));let was=null,got=null
  if((d.style||0)<(S.style||0)&&d.rows.length){toast('Putting the text into the house style…');D=d;number();was=snap();D=null;got=await api('tidy',{doc:d}).catch(()=>null);$('#toast').replaceChildren();if(got){d.rows=got.rows;d.style=got.style}}
  D=V.doc=d;undo=[];redo=[];peaks=null;focusRow=stopAt=wanted=null;cur=curW=-1;reach.t=null;number();draw();deep.watch()
  if(got){save();if(got.n+got.gone+got.ask){undo.push(was);$('.un').disabled=false;toast(tidied(got),'Undo',()=>step(undo,redo))}}
  const at=await api('seat',{id}).catch(()=>null);if(D!=d)return;seat.at=fresh?0:at?.ms||0;if(at){kept=at.file?at:null;form=at.form||'';wordButton();if(!fresh&&!wanted)sit(at)}
  if(fresh&&d.notes.length)toast(d.notes[0].split('\n')[0])
  const s=await ready(id);if(D!=d)return;peaks=s.peaks;if(s.video)film.open(id);audio.src='/sound/'+id;$('.play').disabled=false;if(at?.ms&&!fresh&&!wanted){audio.currentTime=at.ms/1000;tickUI()}V.draw();if(D.fresh&&nameless())whoIs();if(wanted){const[a,b]=wanted;wanted=null;playFrom(a);stopAt=b??null}
 }catch(e){if(D){$$('.ctl button').forEach(b=>b.disabled=true);fail(e,'The recording cannot be played')}else{await home();if(!e.lost)fail(e)}}}
// A long recording needs a moment the first time. Say so, with how far it is.
async function ready(id){let on=true;const d=D,say=async()=>{if(!on||D!=d)return;const q=await api('sound-progress',{id}).catch(()=>null),c=$('.clock');if(!on||D!=d)return;if(q?.on&&c){c.classList.add('wait');c.textContent=q.mine?`Getting the sound ready… ${Math.round(q.p*100)}%`:'Waiting for another recording…'}setTimeout(say,400)};setTimeout(say,250)
 try{return await api('sound',{id})}finally{on=false;const c=$('.clock');if(c&&D==d){c.classList.remove('wait');c.textContent=`${clock(0)} / ${clock(D.ms)}`}}}
// Every changed transcript waits here until it is really saved, also when the cable is out for a while.
const save=()=>{clearTimeout(save.t);save.q.set(D.id,D);mark('Saving…');save.t=setTimeout(()=>save.now(),500)}
save.q=new Map
save.now=async()=>{clearTimeout(save.t);if(save.on)await save.on.catch(()=>{});for(const[id,d]of[...save.q]){save.q.delete(id);save.on=api('save',{doc:d});try{await save.on;if(!save.q.size)mark('Saved')}catch(e){if(!save.q.has(id)&&e.lost)save.q.set(id,d);mark('Not saved');if(e.lost){clearTimeout(save.t);save.t=setTimeout(()=>save.now(),2500);if(!save.told){save.told=true;toast('The other laptop does not answer. Your changes are kept here and saved when it is back.')}return}fail(e,'Your changes are not saved')}finally{save.on=null}}if(!save.q.size){if(save.told)toast('Connected again. Everything is saved.');save.told=false}}
addEventListener('beforeunload',e=>{if(save.q.size)e.preventDefault()})
addEventListener('pagehide',()=>save.now())
const mark=t=>{const e=$('.saved');if(e){e.textContent=t;e.classList.toggle('ok',t=='Saved')}}
// Where the user is: the line on the screen and the time. Opening the transcript again goes back there.
const seat=()=>{if(!D||seat.at==null||!$('.sheet'))return;const s=$('.sheet').getBoundingClientRect(),e=document.elementFromPoint(s.left+s.width/2,s.top+s.height*.3)?.closest('.row')||[...els.values()].find(e=>e.getBoundingClientRect().bottom>s.top+60);if(!e)return;seat.v={id:D.id,row:+e.dataset.id,ms:Math.round(wanted?wanted[0]:audio.src?now():seat.at)};clearTimeout(seat.t);seat.t=setTimeout(seat.put,700)}
seat.put=()=>{clearTimeout(seat.t);const v=seat.v;seat.v=null;if(v)seat.on=api('seat',v).catch(()=>{})}
function sit(at){const e=els.get(at.row);if(!e||!at.row)return;e.scrollIntoView({block:'start'});$('.sheet').scrollTop-=$('.sheet').clientHeight*.25;if(at.row!=D.rows[0]?.id)e.animate([{background:'color-mix(in srgb,var(--focus) 20%,transparent)'},{background:'transparent'}],1800)}
addEventListener('pagehide',()=>{if(D)seat();seat.put()})
const snap=()=>JSON.stringify({speakers:D.speakers,rows:D.rows,name:D.name})
// `r`: only this line changed, so only it and the one after it (its heading) are drawn again.
function change(fn,r){undo.push(snap());if(undo.length>60)undo.shift();redo=[];const was=focusRow;fn();if(r){lines(was,r.id,D.rows[D.rows.indexOf(r)+1]?.id);side();V.draw();$('.un').disabled=false;$('.re').disabled=true}else draw(true);save()}
function step(from,to){if(!from.length)return;to.push(snap());Object.assign(D,JSON.parse(from.pop()));typed=view=null;late=[];draw(true);save()}
const nextId=()=>1+Math.max(0,...D.rows.map(r=>r.id))

function draw(keep){const y=keep&&$('.sheet')?.scrollTop
 if(!keep||!$('.review')){
  root.replaceChildren(h('main.review',h('header.top',h('button.bare',{onclick:home},ico('back'),'All transcripts'),h('input.title',{type:'text','aria-label':'Transcript name',value:D.name,spellcheck:'false',onchange(){const v=this.value.trim();if(v)change(()=>D.name=v);else this.value=D.name}}),h('span.soft.saved.ok',{title:'Every change is saved by itself, in Verbatim'},'Saved'),
    h('button.bare.icon.un',{'aria-label':'Undo',title:'Undo (Ctrl+Z)',onclick:()=>step(undo,redo)},ico('undo')),h('button.bare.icon.re',{'aria-label':'Redo',title:'Redo (Ctrl+Y)',onclick:()=>step(redo,undo)},ico('redo')),h('button.bare.icon.pilcrow',{'aria-label':'Show spaces and paragraph marks',title:'Show spaces and paragraph marks (Ctrl+Shift+8)','aria-pressed':String(marks.on),onclick:marks.flip,oncontextmenu(e){e.preventDefault();pen.box()}},h('b','¶')),h('button.bare.icon',{'aria-label':'Find and replace',title:'Find and replace (Ctrl+F)',onclick:find},ico('find')),h('button.bare.icon',{'aria-label':'More',title:'More',onclick(){moreMenu(this)}},ico('more')),h('.keep')),
   h('.mid',h('.sheet',{onscroll:()=>seat()},h('.rows'+(marks.on?'.marks':''))),h('aside.col',h('.film',{hidden:true}),h('.hint.deep',{hidden:true,role:'status'}),h('.side'))),
   h('footer.player',h('.ctl',h('button.bare.icon.p-back',{'aria-label':'Back 3 seconds',title:'Back 3 seconds (Alt+Left)',onclick:()=>skip(-3)},ico('b3')),h('button.main.play.p-play',{'aria-label':'Play',title:'Play or pause (Ctrl+Space)',disabled:!audio.src,onclick:toggle},ico('play')),h('button.bare.icon.p-fwd',{'aria-label':'Forward 3 seconds',title:'Forward 3 seconds (Alt+Right)',onclick:()=>skip(3)},ico('f3')),h('span.clock.num')),
    h('.ribbon',{role:'slider',tabindex:'0','aria-label':'Position in the recording','aria-valuemin':'0','aria-valuemax':String(Math.round(D.ms/1000))},h('canvas'),h('.tip.num',{hidden:true})),
    h('.right',h('button.bare.boost',{'aria-pressed':String(!!boost.on),title:'Make quiet voices louder while you listen',onclick:boost},ico('ear'),'Boost'),h('label.rate',h('span.soft','Speed '),h('select',{'aria-label':'Playback speed',onchange(){audio.playbackRate=+this.value}},[.5,.75,1,1.25,1.5,2].map(v=>h('option',{value:String(v),selected:v==(audio.playbackRate||1)},v+'×'))))))))
  ribbon();wordButton()}
 const rows=$('.rows');els.clear();flow.clear();rows.replaceChildren(...D.rows.map((r,i)=>rowEl(r,i)));side();if(y!=null)$('.sheet').scrollTop=y
 $('.title').value=D.name;$('.un').disabled=!undo.length;$('.re').disabled=!redo.length;cur=curW=-1;V.draw();tickUI();find.paint?.()}
function rowEl(r,i){const isNew=!i||D.rows[i-1].spk!=r.spk,at=focusRow==r.id,t=todo(r),open=t.length>0,doubt=t.some(x=>kinds(r,x.a).includes('who'))
 const e=h('.row'+(isNew?'.new':sentences(i).fresh?'.para':'')+(marks.on&&marks.ends(i)?'.end':'')+(open?'.todoline':'')+(at?'.at':'')+(doubt?'.whom':''),{style:col(r.spk),'data-id':String(r.id)},
  open&&noOf(r)?h('span.no.num'+tintOf(r),{'aria-label':'Correction '+noOf(r)},String(noOf(r))):null,
  h('button.t.num',{title:'Listen from here',onclick:()=>playFrom(r.s)},clock(r.s)),
  h('.body',h('button.who',{title:nameOf(r.spk)+'. Click to change who says this',onclick(){whoMenu(this,r)}},nameOf(r.spk),ico('down')),at&&(open||typed?.r==r||view?.r==r)?why(r):fixes.on?.id==r.id&&fixes.bar(r),textEl(r)))
 els.set(r.id,e);return e}
// Every place to check has a number that stays the same while you work.
const asked=r=>(r.alts||[]).filter(a=>a.kind=='ask'||a.kind=='who'||a.kind=='stop')
function number(){let n=0,f=0;for(const r of D.rows){for(const a of r.alts||[])if(a.kind=='fixed')a.no=++f;const q=asked(r);q.forEach(a=>{if(a.kind=='ask'&&!a.word&&!a.done&&!a.n)a.gone=true});q.forEach(a=>a.no=shown(r,a)?++n:0);r.no=(r.flags.some(f=>f!='ask')||r.flags.length&&!q.length)&&shown(r)?++n:0}number.all=n;number.fixed=f}
const noOf=r=>{const x=todo(r)[0];return x?x.a?x.a.no:r.no:r.no||asked(r).at(-1)?.no}
function show(k){if(k==only)return;only=k;typed=view=live=null;late=[];focusRow=null;here=0;number();draw(true)}
function why(r){const e=whyBar(r),n=typed?.r==r&&typed.a?.no||view?.r==r&&(view.a?view.a.no:r.no)||noOf(r),b=(i,t,to,dir)=>h('button.bare.icon.'+dir,{'aria-label':t,title:`${t} (Alt+${dir=='prev'?'Up':'Down'})`,disabled:!to,onclick:()=>look(dir=='prev'?-1:1)},ico(i))
 if(n){here=n;e.prepend(h('.cno.num',b('back','Previous correction',n>1,'prev'),h('b',`Correction ${n.toLocaleString()} of ${number.all.toLocaleString()}`),only!='all'&&h('span.onlyk',KINDS.find(k=>k[0]==only)[1]),b('on','Next correction',n<number.all,'next')))}return e}
// The same for a line with the caret in it: everything but its text, so that typing can go on.
function around(e,n,id){els.set(id,e);e.className=n.className;$('.no',e)?.remove();const no=$('.no',n);if(no)e.prepend(no);$('.why',e)?.remove();const w=$('.why',n);if(w)$('.text',e).before(w)}
// Draws only these lines again: a long transcript has thousands.
function lines(...ids){for(const id of new Set(ids)){const i=D.rows.findIndex(x=>x.id==id),e=els.get(id);if(i<0||!e)continue;const n=rowEl(D.rows[i],i);if(e.querySelector('.text:focus'))around(e,n,id);else e.replaceWith(n)}cur=curW=-1;tickUI();find.paint?.()}
// Looking back and forth through all corrections, answered or not. It changes nothing by itself.
let view=null,here=0
const places=()=>D.rows.flatMap(r=>[...asked(r).filter(a=>a.no).map(a=>({r,a,no:a.no})),...(r.no?[{r,a:null,no:r.no}]:[])])
const settled=(r,a)=>a?a.done||r.done:!whole(r)
function look(dir){document.activeElement?.blur();const l=places(),to=dir>0?l.find(p=>p.no>here):l.findLast(p=>p.no<here);if(!to)return toast(dir>0?'That is the last correction':'That is the first correction')
 const was=focusRow;typed=live=null;late=[];view={r:to.r,a:to.a};focusRow=to.r.id;here=to.no;fixes.on=null
 lines(was,focusRow);els.get(focusRow).scrollIntoView({block:'center'});hear(to.r,to.a||undefined);ahead()}
// An answered correction: what it says now, and the ways to change the answer.
function doneBar(r,a){const on=()=>{const n=todo(r).length?r:nextDue(r);view=live=null;onward(n)},yes=h('button.yes',{title:'Ctrl+Enter',onclick:on},'Go on checking'),again=h('button',{onclick:()=>hear(r,a||undefined)},'Listen again'),tail=' To change it, type in the line.'
 if(!a)return h('.why.seen',h('span','Checked.'+tail),again,yes)
 if(a.kind=='who')return h('.why.seen',h('span',`Checked. ${nameOf(r.spk)} says this.`),again,nameOf(r.spk)!=a.say&&D.speakers.some(s=>s.name==a.say)?h('button',{onclick:()=>answer(r,a,a.say)},'Change to '+a.say):null,yes)
 const i=altAt(r,a),cur=altText(r,a),opts=i<0?[]:[a.was,a.say,a.or].filter((x,k,l)=>x&&x!=cur&&l.indexOf(x)==k)
 return h('.why.seen',h('span',(cur?`Checked. The line says ${cutq(cur,70)}.`:'Checked.')+(opts.length?'':tail)),again,opts.map(x=>h('button',{onclick:()=>answer(r,a,x)},a.kind=='stop'&&/[.?]$/.test(x)?'Put the full stop back':a.kind=='stop'?stopSay(x):'Use '+cutq(x,24))),i>=0&&cur&&cur==a.say&&!a.was?h('button',{onclick:()=>answer(r,a,'')},'Leave it out'):null,yes)}
function answer(r,a,say){const keep=view;change(()=>{if(a.kind=='who'){const i=D.speakers.findIndex(s=>s.name==say);if(i>=0)r.spk=i}else{putWords(r,a,say);follow(r,a,say)}});view=keep;focusRow=r.id;draw(true);hear(r,a)}
function whyBar(r){if(view?.r==r&&typed?.r!=r){if(settled(r,view.a))return doneBar(r,view.a);if(view.a)return altBar(r,view.a);return rowBar(r)}if(typed?.r==r&&!r.flags.includes('new')&&typed.a?.kind!='who')return typedBar(r);const a=openAlt(r);return a?altBar(r,a):rowBar(r)}
function rowBar(r){const k='.why'+tint(r);if(r.flags.includes('new'))return h(k,h('span',WHY.new),h('button',{onclick:()=>hear(r)},'Listen again'),h('button',{onclick(){const n=nextDue(r);change(()=>{D.rows.splice(D.rows.indexOf(r),1);focusRow=null});onward(n)}},'Leave it out'),h('button.yes',{title:'Ctrl+Enter',onclick:()=>right(r)},'Add it'))
 return h(k,h('span',r.guess&&why.open==r.id?`A guess, often wrong: “${r.guess}”`:WHY[(only=='who'?['speaker','overlap']:['new','deep','gap','recovered','overlap','speaker','words','ask']).find(f=>r.flags.includes(f))]),h('button',{onclick:()=>hear(r)},'Listen again'),r.guess&&r.flags.includes('gap')&&why.open!=r.id&&h('button',{title:'Listen first: seeing a guess can make you hear it',onclick(){why.open=r.id;draw(true)}},'Show a guess'),r.guess&&why.open==r.id&&h('button',{onclick(){const n=nextDue(r);change(()=>{r.text=r.guess;r.words=[];retime(r);r.done=true;focusRow=null});onward(n)}},'Use this'),['gap','recovered','deep'].some(f=>r.flags.includes(f))&&h('button',{onclick(){const n=nextDue(r);change(()=>{D.rows.splice(D.rows.indexOf(r),1);focusRow=null});onward(n)}},'Remove line'),r.text!=INAUDIBLE&&h('button',{title:`Writes ${see(INAUDIBLE)} over the underlined words, or the whole line if the line itself is in doubt`,hidden:r.flags.every(f=>f=='overlap'||f=='speaker'),onclick:()=>cantHear(r)},"Can't hear it"),h('button.yes',{title:'Ctrl+Enter',onclick:()=>right(r)},'Looks right'))}
/* Shortcuts, as in Word: a word that stands alone and is in the list is replaced when Space is typed after it. */
const short={list:{},async load(){const r=await api('short').catch(()=>null);if(r)short.list=r.list||{}},
 has:k=>Object.prototype.hasOwnProperty.call(short.list,k),
 // "Db" at the start of a sentence counts as "db", and what it becomes begins with a capital letter.
 find(w){if(short.has(w))return short.list[w];const l=w[0].toLowerCase()+w.slice(1);return l!=w&&short.has(l)?recase1(short.list[l]):null},
 // Dots for what cannot be heard become the mark of this kind of file, however the spaces between them were typed.
 text(v){const q=house().unclear,dots=x=>/^[.…\s]+$/.test(x)&&/\s/.test(x)&&x.replace(/[^.]/g,'').length>3;return dots(v)&&dots(q)?q:v},
 type(e,t){if(e.inputType!='insertText'||e.data!=' '||e.isComposing)return;const s=getSelection(),n=caret(t);if(!s.isCollapsed||n<1)return
  const w=t.textContent.slice(0,n).match(/\S+$/)?.[0],v=w&&short.find(w);if(!v)return
  // from the start of the word to the caret, also when it lies in several pieces of the line
  const g=document.createRange(),at=k=>{const f=document.createTreeWalker(t,4);let x,l=k;while(x=f.nextNode()){if(l<x.length||l==x.length&&k==n)return[x,l];l-=x.length}return[t,t.childNodes.length]}
  g.setStart(...at(n-w.length));g.setEnd(...at(n));s.removeAllRanges();s.addRange(g);e.preventDefault();document.execCommand('insertText',false,short.text(v)+' ')}}
const recase1=t=>t.replace(/^\P{L}*\p{L}/u,c=>c.toUpperCase())
function shortBox(){const d=box('.shorts',h('div')),l={...short.list};let q='',busy=false
 const put=async()=>{try{short.list=(await api('short',{list:l})).list}catch(e){fail(e)}}
 const list=h('.shl'),num=h('p.soft.shn'),a=h('input',{type:'text',maxlength:'40',placeholder:'db',spellcheck:'false','aria-label':'You type'}),b=h('input',{type:'text',maxlength:'2000',placeholder:house().unclear,spellcheck:'false','aria-label':'It becomes'})
 const draw=()=>{const k=Object.keys(l),f=k.filter(x=>!q||x.toLowerCase().includes(q)||l[x].toLowerCase().includes(q)).sort((x,y)=>x.localeCompare(y));num.textContent=!k.length?'None yet.':q?`${f.length.toLocaleString()} of ${k.length.toLocaleString()}`:count(k.length,'shortcut')
  list.replaceChildren(...f.slice(0,200).map(x=>h('.sh',h('b',x),h('span.cut',{title:l[x]},l[x]),h('button.bare.icon',{'aria-label':'Delete '+x,title:'Delete',onclick(){delete l[x];put();draw()}},ico('bin')))),f.length>200?h('p.soft',`And ${(f.length-200).toLocaleString()} more. Search to find one.`):'')}
 const add=()=>{const k=a.value.trim(),v=b.value.trim();if(!k||!v)return(k?b:a).focus();if(/\s/.test(k))return toast('A shortcut is one word, without spaces');l[k]=v;a.value=b.value='';q='';s.value='';put();draw();a.focus()}
 const s=h('input',{type:'text',placeholder:'Search','aria-label':'Search the shortcuts',oninput(){q=this.value.trim().toLowerCase();draw()}})
 a.onkeydown=b.onkeydown=e=>{if(e.key=='Enter')add()}
 const from=(what,label,wait)=>h('button.line',{async onclick(){if(busy)return;busy=true;this.disabled=true;this.textContent=wait;try{const r=await api(what);if(!r.cancelled){short.list=r.list;Object.assign(l,r.list);draw();toast(r.new?`${count(r.new,'new shortcut')} from Word`:r.found?'You already have all of these shortcuts':'No shortcuts were found')}}catch(e){fail(e,'The shortcuts could not be read')}busy=false;this.disabled=false;this.textContent=label}},label)
 fill(d,h('h2','Shortcuts'),h('p','Type a shortcut in a transcript and press Space: it is replaced, as in Word. It must stand alone. Inside a longer word it is left as it is.'),
  h('.set',h('div',h('b','From Word'),h('small','Copies the AutoCorrect list of Word on this laptop. Save and close Word first. Nothing in Word changes.')),from('short-word','Get them from Word','Reading…')),
  h('.set',h('div',h('b','From a file'),h('small','Normal.dotm in the folder Templates, or MSO1033.acl in the folder Office. Word keeps most shortcuts in the second one.')),from('short-file','Choose a file…','Reading…')),
  h('.shadd',h('label.fld','You type',a),h('label.fld','It becomes',b),h('button.line',{onclick:add},'Add')),h('.shtop',num,s),list,h('.end',h('button.main',{onclick:()=>d.close()},'Done')));draw()}
function textEl(r){const t=h('.text',{contenteditable:'plaintext-only',spellcheck:'true',role:'textbox','aria-label':'What '+nameOf(r.spk)+' says at '+clock(r.s)});paintText(t,r)
 let before=null
 t.onbeforeinput=e=>short.type(e,t)
 t.onfocus=()=>{before=snap();t.dirty=false;seat()}
 t.oninput=()=>{if(!t.dirty){t.dirty=true;undo.push(before);redo=[];$('.un').disabled=false}const was=typed?.r==r,a=was?typed.a:view?.r==r?view.a:focusRow==r.id&&due(r)?openAlt(r):null,mine=a?.mine;r.text=hide(t.textContent);retime(r);save();if(was?mine!=a?.mine:focusRow==r.id&&(due(r)||view?.r==r)){typed={r,a};$('.why',els.get(r.id))?.replaceWith(why(r))}}
 t.onblur=()=>{if(bare(r)&&(!t.dirty||blank.ids.has(r.id))){t.dirty=false;return blank.sweep()}if(!t.dirty)return;t.dirty=false;if(!r.text){r.text=INAUDIBLE;r.words=[]}if(D?.rows.includes(r)){if(due(r)){if(!stillOpen(r)){r.done=true;els.get(r.id)?.classList.remove('todoline')}else if(r.flags.some(f=>f!='ask'))r.flags=['ask'];save()}paintText(t,r);side()}}
 t.onpointerdown=()=>walk.x=null
 t.onclick=()=>{const w=wordAt(r,t);if(w&&!t.dirty)seek(w.s)}
 t.onkeydown=e=>{if(walk.key(e,t))e.preventDefault()
  else if(e.key=='Enter'&&!e.ctrlKey){e.preventDefault();split(r,t)}
  else if(e.key=='Backspace'&&caret(t)==0&&getSelection().isCollapsed){e.preventDefault();joinUp(r)}
  else if(e.key=='Delete'&&!e.ctrlKey&&getSelection().isCollapsed&&caret(t)==t.textContent.length){const n=D.rows[D.rows.indexOf(r)+1];if(n){e.preventDefault();if(t.dirty)t.blur();joinUp(n)}}
  else if((e.ctrlKey||e.metaKey)&&'zy'.includes(e.key.toLowerCase())&&!t.dirty){e.preventDefault();t.blur();e.key.toLowerCase()=='z'&&!e.shiftKey?step(undo,redo):step(redo,undo)}
  else if(e.key=='Escape')t.blur()}
 return t}
/* How large the ¶ is and its colour. Kept on this laptop. */
const pen={size:150,color:'',COLORS:[['','Blue','var(--focus)'],['var(--head)','Red'],['var(--s2)','Green'],['var(--s3)','Purple'],['var(--soft)','Grey'],['var(--ink)','Like the text']],
 init(){try{pen.size=Math.min(250,Math.max(100,+localStorage.markSize||150));const c=localStorage.markColor||'';pen.color=/^#[0-9a-f]{6}$/i.test(c)||pen.COLORS.some(x=>x[0]==c)?c:''}catch{}pen.put()},
 put(){const s=document.documentElement.style;s.setProperty('--pm',pen.size/100);s.setProperty('--pc',pen.color||'var(--focus)');try{localStorage.markSize=pen.size;localStorage.markColor=pen.color}catch{}},
 box(){const d=box('',h('div')),num=h('b.pnum'),own=h('input',{type:'color','aria-label':'Another colour',title:'Another colour',oninput(){pen.color=this.value;say()}}),range=h('input',{type:'range',min:'100',max:'250',step:'10','aria-label':'Size',oninput(){pen.size=+this.value;say()}})
  const sw=pen.COLORS.map(([c,n,v])=>h('button.swatch',{'aria-label':n,title:n,style:`--w:${v||c}`,onclick(){pen.color=c;say()}})),say=()=>{pen.put();num.textContent=pen.size+'%';range.value=pen.size;sw.forEach((b,i)=>b.setAttribute('aria-pressed',String(pen.COLORS[i][0]==pen.color)));const o=pen.color[0]=='#';own.classList.toggle('on',o);if(o)own.value=pen.color}
  fill(d,h('h2','Paragraph mark'),h('p','How the ¶ and the dots between words look in a transcript. Only on the screen, never in the Word file.'),h('.trypen.marks',h('.row.end',h('.text',...['I','closed','the','door.'].flatMap((w,i)=>i?[h('span.sp',' '),h('span',w)]:[h('span',w)])))),
   h('.set',h('b','Size'),range,num),h('.set',h('b','Colour'),h('.swatches',sw,own)),h('.end',h('button.bare',{onclick(){pen.size=150;pen.color='';say()}},'As it was'),h('button.main',{onclick:()=>d.close()},'Done')));say()}}
pen.init()
/* What Word shows with its ¶ button: a dot for each space and ¶ where a paragraph ends. Only on the screen. */
const marks={on:(()=>{try{return localStorage.marks=='1'}catch{return false}})(),ends:i=>{const n=D.rows[i+1];return!n||n.spk!=D.rows[i].spk||!!sentences(i+1).fresh},
 flip(){marks.on=!marks.on;try{localStorage.marks=marks.on?'1':''}catch{}const a=document.activeElement;if(a?.closest('.text'))a.blur();$('.pilcrow')?.setAttribute('aria-pressed',String(marks.on));$('.rows')?.classList.toggle('marks',marks.on);if(D)draw(true)}}
function paintText(t,r){if(!r.words.length){t.replaceChildren(...ink(r.text));return}
 const mark={};for(const a of r.alts||[]){if(a.kind=='who'||a.kind=='back'||a.done||a.kind!='fixed'&&(!due(r)||!shown(r,a)))continue;const i=altAt(r,a),k=tint(r,a);if(i<0)continue;if(a.n)for(let j=i;j<i+a.n;j++)mark[j]=a.kind=='fixed'?'.fix':'.low'+k;else if(a.kind!='fixed')mark[i]=(a.before?'.before':'.after')+k}
 const unsure=whole(r)&&shown(r)&&only!='who'&&only!='miss',n=sentences(D.rows.indexOf(r)).from;let c=n
 const out=[];r.words.forEach((w,i)=>{const next=r.words[i+1]?.t;if(i&&!glued(r.words[i-1].t,w.t))out.push(marks.on?h('span.sp',' '):' ');let end='';if(full(w.t,next)&&next!=null){c++;end='.gap';if(c%MOST==0)end='.gap.brk'}
  out.push(h('span'+(mark[i]||(w.p<.45&&unsure&&/[\p{L}\p{N}]/u.test(w.t)?'.low.k-word':''))+end,/^\.(before|after)/.test(mark[i]||'')?{title:mark[i].endsWith('stop')?'A full stop is in question here':'Possible missing words: something is heard here that the transcript does not have'}:null,ink(w.t)))});t.replaceChildren(...out)}
/* The same rules as src/style.rs: where a sentence ends, and three of them to a paragraph. */
const MOST=3,SHORT=/^(mr|mrs|ms|dr|st|prof|sgt|cst|insp|cpl|det|supt|lt|col|gen|capt|jr|sr|vs|approx|ave|blvd|rd|dept|apt|ext|inc|ltd|corp|e\.g|i\.e|ph\.d)$/
const core=t=>t.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu,''),big=t=>{const c=t.match(/\p{L}/u)?.[0];return!!c&&c!=c.toLowerCase()}
const recase=(t,up)=>t.replace(/[\p{L}\p{N}]/u,c=>up?c.toUpperCase():c.toLowerCase())
function full(t,next){const k=t.replace(/["”'’)]+$/,'');if(/[?!]$/.test(k))return k.length>1;if(!/[^.]\.$/.test(k)||!/[\p{L}\p{N}]/u.test(k))return false
 const w=core(k).toLowerCase(),letter=/^\p{L}$/u.test(w)&&w!='i'&&big(k);if(SHORT.test(w)||letter&&next!=null||w=='no'&&/^\d/.test(next||''))return false
 return!((w=='etc'||/^\p{L}(\.\p{L})+$/u.test(w))&&next!=null&&!big(next))}
// How many sentences of the paragraph came before this line, and whether a new paragraph begins with it.
const flow=new Map
const counts=r=>r.done||!r.flags.includes('new')
function sentences(i){const own=D.word&&!D.fresh;let k=i;const st=[];while(k>=0&&!flow.has(D.rows[k].id)){st.push(k);if(own||!k||D.rows[k].br||D.rows[k-1].spk!=D.rows[k].spk){break}k--}
 for(const x of st.reverse()){const r=D.rows[x],p=own||!x||r.br||D.rows[x-1].spk!=r.spk?null:flow.get(D.rows[x-1].id);let n=p?p.to:0;const from=n%MOST,w=r.words.length?r.words.map(w=>w.t):r.text.split(' ');if(counts(r))w.forEach((t,j)=>{if(full(t,w[j+1]??(D.rows[x+1]?.spk==r.spk?D.rows[x+1].text.split(' ')[0]:undefined)))n++})
  flow.set(r.id,{from,to:n,fresh:!!p&&p.to>0&&p.to%MOST==0||!!r.br&&!!x&&D.rows[x-1].spk==r.spk})}
 return flow.get(D.rows[i]?.id)||{from:0}}
// What cannot be heard is one word inside the app. On the screen and on paper it is written the way this kind of file wants it.
const house=()=>{const l=S.settings?.houses||[];return l.find(x=>x.name==D?.house)||l.find(x=>x.name==S.settings.house)||l[0]||{name:'',unclear:INAUDIBLE,over:'(over talk)'}}
const see=t=>{if(!t.includes('['))return t;const q=house();return t.replaceAll(INAUDIBLE,q.unclear).replaceAll(OVER,q.over)}
const hide=t=>{const q=house();t=t.replace(/\s+/g,' ').trim();for(const[a,b]of[[q.unclear,INAUDIBLE],[q.over,OVER]])if(a.trim())t=t.replaceAll(a.replace(/\s+/g,' ').trim(),b);return t}
// A word as it is shown: marks in one piece, the letters of 13th raised.
function ink(t){const out=[];let at=0;for(const m of t.matchAll(/\[inaudible\]|\[overtalk\]|(?<=\d)(?:st|nd|rd|th)(?![\p{L}\p{N}])/giu)){if(m.index>at)out.push(t.slice(at,m.index));out.push(m[0][0]=='['?h('span.dots',{contenteditable:'false',title:'Click, then type what you hear',onclick(){const g=document.createRange();g.selectNode(this.parentElement.matches('.text')?this:this.parentElement);getSelection().removeAllRanges();getSelection().addRange(g)}},see(m[0])):h('sup',m[0]));at=m.index+m[0].length}if(at<t.length)out.push(t.slice(at));return out}
const cjk=/[\u3040-\u30ff\u3400-\u9fff\uff00-\uffef]/
const glued=(a,b)=>cjk.test(a.slice(-1))&&cjk.test(b[0])
function caret(t){const s=getSelection();if(!s.rangeCount||!t.contains(s.anchorNode))return-1;const r=document.createRange();r.selectNodeContents(t);r.setEnd(s.anchorNode,s.anchorOffset);return r.toString().length}
function setCaret(t,n){t.focus();const w=document.createTreeWalker(t,4);let x;while(x=w.nextNode()){if(n<=x.length){getSelection().collapse(x,n);return}n-=x.length}getSelection().selectAllChildren(t);getSelection().collapseToEnd()}
function wordAt(r,t){let n=caret(t);if(n<0||!r.words.length)return;for(let i=0,p=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))p++;p+=see(r.words[i].t).length;if(n<=p)return r.words[i]}}
// Edited words keep the time of the words they replace, so highlighting and subtitles stay in step.
function retime(r){const a=r.words,b=r.text.split(' ').filter(Boolean),k=x=>x.toLowerCase().replace(/[^\p{L}\p{N}]/gu,'')||x
 if(!b.length)return void(r.words=[]);let i=0;while(i<a.length&&i<b.length&&k(a[i].t)==k(b[i]))i++
 let j=0;while(j<a.length-i&&j<b.length-i&&k(a[a.length-1-j].t)==k(b[b.length-1-j]))j++
 if(i<a.length-j||i<b.length-j)for(const x of r.alts||[]){if(x.kind!='ask'&&x.kind!='stop'||x.done)continue;const at=altAt(r,x);if(at<0)continue;const from=x.n?at:x.before?at:at+1,to=from+x.n,end=a.length-j;if(x.n?i<to&&end>from||i==end&&i>from&&i<to:i<=from&&from<=end)x.mine=true}
 const n=b.length-i-j,cut=a.slice(i,a.length-j),s=cut[0]?.s??a[i-1]?.e??r.s,e=Math.max(s+(j?0:n),cut.at(-1)?.e??a[a.length-j]?.s??r.e),d=(e-s)/Math.max(1,n)
 r.words=[...a.slice(0,i).map((w,x)=>({...w,t:b[x]})),...b.slice(i,i+n).map((t,x)=>({t,s:Math.round(s+d*x),e:Math.round(s+d*(x+1)),p:1})),...a.slice(a.length-j).map((w,x)=>({...w,t:b[b.length-j+x]}))]}
/* Enter, as in Word: a new line from here on, or an empty one to type in at the end or the beginning.
   Empty ones are taken away again when nothing was written in them. */
const bare=r=>!r.text.trim()
const blank={at:-1,ids:new Set(),sweep(){setTimeout(()=>{if(!D||$('.menu,dialog'))return;const a=document.activeElement,l=D.rows.filter(r=>bare(r)&&!els.get(r.id)?.contains(a));if(!l.length)return
  for(const r of l){D.rows.splice(D.rows.indexOf(r),1);els.get(r.id)?.remove();els.delete(r.id)}if(blank.at==undo.length&&undo.length)undo.pop();blank.at=-1;flow.clear();$('.un').disabled=!undo.length;cur=curW=-1;save();V.draw()},60)}}
function split(r,t){if(bare(r)||!t.textContent.trim())return;const txt=t.textContent,num=s=>hide(s).split(/\s+/).filter(Boolean).length,all=num(txt);let n=Math.max(0,caret(t))
 // Never through the middle of a mark such as the dots.
 while(n<txt.length&&/\S/.test(txt[n])&&!/[\p{L}\p{N}]/u.test(txt[n])&&num(txt.slice(0,n))+num(txt.slice(n))>all+1)n++
 while(n<txt.length&&num(txt.slice(0,n))+num(txt.slice(n))>all+1)n++
 const A=hide(txt.slice(0,n)).trim(),B=hide(txt.slice(n)).trim(),id=nextId();t.dirty=false
 change(()=>{const text=hide(txt).trim();if(text!=r.text){r.text=text;retime(r)}const i=D.rows.indexOf(r),next=D.rows[i+1]
  if(!B){const s=r.words.at(-1)?.e??r.e;D.rows.splice(i+1,0,{id,spk:r.spk,s,e:Math.max(s+300,next?.s??0),text:'',words:[],flags:[],done:true,br:true})}
  else if(!A){const p=D.rows[i-1],s=p?Math.min(r.s,p.words.at(-1)?.e??p.e):Math.max(0,r.s-300);D.rows.splice(i,0,{id,spk:r.spk,s,e:Math.max(s+1,r.s),text:'',words:[],flags:[],done:true,br:true});if(p?.spk==r.spk)r.br=true}
  else{if(!r.words.length)retime(r);const c=Math.min(r.words.length-1,num(A)),w=r.words.splice(Math.max(1,c)),at=w[0]?.s??Math.round((r.s+r.e)/2),b={...r,id,s:at,text:B,words:w,br:true,alts:(r.alts||[]).filter(a=>a.at>=at)};r.alts=(r.alts||[]).filter(a=>a.at<at);r.e=Math.max(r.s+50,Math.min(at,r.words.at(-1)?.e??at));r.text=A
   D.rows.splice(i+1,0,b);const sure=x=>Math.min(1,...x.words.map(w=>w.p??1)),off=r.flags.includes('words')&&sure(b)<sure(r)?r:b;off.flags=off.flags.filter(f=>f=='ask')
   for(const x of[r,b]){retime(x);if(x==off&&!x.flags.length)x.done=true;if(x.flags.includes('ask')&&!openAll(x)){x.flags=x.flags.filter(f=>f!='ask');if(!x.flags.length)x.done=true}}number()}})
 if(!A||!B)blank.ids.add(id);blank.at=!B?undo.length:-1;const e=els.get(id);setCaret($('.text',e),0);walk.show($('.text',e))
 if(D.speakers.length>1)toast(`New line for ${nameOf(r.spk)}`,'Someone else',()=>{const x=D.rows.find(x=>x.id==id);if(x)whoMenu($('.text',els.get(id)),x,'Who says this line?',i=>{setWho(x,i);setTimeout(()=>{const t=els.get(id)&&$('.text',els.get(id));if(t)setCaret(t,0)})})})}
/* The arrow keys go through the whole transcript as if it were one text. Up and down keep their place
   across short lines. With Shift the keys select, inside one line of the transcript only. */
const walk={x:null,
 near(t,d){const l=$$('.rows .text');for(let i=l.indexOf(t)+d;l[i];i+=d)if(l[i].offsetParent)return l[i]},
 // Where the caret is on the screen. Where a line wraps, the place belongs to the line that begins there.
 box(t){const s=getSelection(),g=s.getRangeAt(0),l=[...g.getClientRects()],b=l.at(-1);if(b?.height)return b;const n=caret(t),all=t.textContent.length;if(!all)return t.getBoundingClientRect()
  const g2=walk.part(t,n<all?n:n-1,n<all?n+1:n),c=[...g2.getClientRects()].at(-1);return n<all?c:{left:c.right,top:c.top,bottom:c.bottom,height:c.height}},
 part(t,a,b){const g=document.createRange(),w=document.createTreeWalker(t,4);let x,n=0,from=false;g.selectNodeContents(t);while(x=w.nextNode()){if(!from&&a<n+x.length){g.setStart(x,a-n);from=true}if(b<=n+x.length){g.setEnd(x,b-n);break}n+=x.length}return g},
 // The place in `t` nearest to x on its first or last line.
 land(t,d){t.focus({preventScroll:true});const n=t.textContent.length;if(!n)return setCaret(t,0)
  const top=i=>{const c=walk.part(t,i,i+1).getClientRects();return c[c.length-1]},edge=top(d>0?0:n-1);let best=d>0?0:n,far=1e9
  for(let k=0;k<n;k++){const i=d>0?k:n-1-k,c=top(i);if(!c?.height)continue;if(Math.abs(c.top-edge.top)>edge.height*.6)break;const a=Math.abs(c.left-walk.x),b=Math.abs(c.right-walk.x);if(a<far){far=a;best=i}if(i==n-1&&b<far){far=b;best=n}}
  setCaret(t,best)},
 show(t){const s=$('.sheet'),b=walk.box(t),v=s.getBoundingClientRect();if(b.top<v.top+70)s.scrollTop-=v.top+70-b.top;else if(b.bottom>v.bottom-60)s.scrollTop+=b.bottom-v.bottom+60},
 key(e,t){const k=e.key,up=k=='ArrowUp',down=k=='ArrowDown',left=k=='ArrowLeft',right=k=='ArrowRight';if(!up&&!down){if(k!='Shift'&&k!='Control')walk.x=null}
  if(e.shiftKey||e.altKey||e.metaKey||e.isComposing||!getSelection().isCollapsed)return false
  if(e.ctrlKey&&(k=='Home'||k=='End')){const l=$$('.rows .text').filter(x=>x.offsetParent),o=k=='Home'?l[0]:l.at(-1);setCaret(o,k=='Home'?0:o.textContent.length);walk.show(o);return true}
  if(left||right){const n=caret(t);if(left?n!=0:n!=t.textContent.length)return false;const o=walk.near(t,left?-1:1);if(!o)return false;setCaret(o,left?o.textContent.length:0);walk.show(o);return true}
  if(!up&&!down||e.ctrlKey)return false
  const b=walk.box(t),end=walk.part(t,0,1).getClientRects(),last=walk.part(t,t.textContent.length-1,t.textContent.length).getClientRects(),f=up?end[0]:last[last.length-1];walk.x??=b.left
  if(f&&Math.abs(f.top-b.top)>b.height*.6)return false
  const o=walk.near(t,up?-1:1);if(!o)return false;walk.land(o,up?-1:1);walk.show(o);return true}}
function joinUp(r){const i=D.rows.indexOf(r);if(i<1)return;const p=D.rows[i-1];if(bare(r)||bare(p)){const gone=bare(r)?r:p,to=bare(r)?p:r;$('.text',els.get(r.id)).dirty=false;change(()=>{D.rows.splice(D.rows.indexOf(gone),1)});const t=$('.text',els.get(to.id));return setCaret(t,to==p?t.textContent.length:0)}const n=see(p.text).length+1;$('.text',els.get(r.id)).dirty=false
 change(()=>{if(!p.words.length)p.words=[{t:p.text,s:p.s,e:p.e,p:1}];if(!r.words.length)r.words=[{t:r.text,s:r.s,e:r.e,p:1}];p.text+=' '+r.text;p.words=[...p.words,...r.words];p.e=Math.max(p.e,r.e);const d=due(r)||due(p);p.flags=[...new Set([...(due(p)?p.flags:[]),...(due(r)?r.flags:[])])];p.done=!d&&p.flags.length>0;D.rows.splice(i,1)});setCaret($('.text',els.get(p.id)),n)}

function whoMenu(at,r,title,give=i=>setWho(r,i)){const m=menu(at,[title&&h('div',{style:'padding:7px 10px;font-weight:600'},title),D.speakers.map((s,i)=>h('button',{style:col(i),role:'menuitem',onclick(){closeMenu();if(i!=r.spk)change(()=>give(i));else if(bare(r))setCaret($('.text',els.get(r.id)),0)}},h('i'),h('span.cut',{style:'max-width:200px'},s.name),h('span.key',i==r.spk?'✓':i<9?i+1:''))),h('hr'),
  h('button',{role:'menuitem',onclick(){closeMenu();ask('New speaker','Name',`Speaker ${D.speakers.length+1}`,v=>change(()=>{D.speakers.push({name:v});give(D.speakers.length-1)}))}},'New speaker…')])
 m.onkeydown=e=>{const b=$$('button',m),i=b.indexOf(document.activeElement);if(e.key>='1'&&e.key<='9'&&D.speakers[e.key-1]){e.preventDefault();b[e.key-1].click()}else if(e.key=='ArrowDown'||e.key=='ArrowUp'){e.preventDefault();b[(i+(e.key=='ArrowDown'?1:-1)+b.length)%b.length].focus()}}}
// Select words, then say who said them: the row is cut around the selection.
function picked(){const q=getSelection();if(!q.rangeCount||q.isCollapsed)return;const g=q.getRangeAt(0),t=(g.startContainer.nodeType==3?g.startContainer.parentElement:g.startContainer).closest?.('.text');if(!t||!t.contains(g.endContainer))return
 const r=D?.rows.find(r=>els.get(r.id)?.contains(t));if(!r||r.words.length<2)return;const c=document.createRange();c.selectNodeContents(t);c.setEnd(g.startContainer,g.startOffset);const a=c.toString().length,b=a+g.toString().length;let from=-1,to=-1
 for(let i=0,p=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))p++;const e=p+see(r.words[i].t).length;if(e>a&&p<b){if(from<0)from=i;to=i}p=e}
 return from<0?null:{r,from,to,box:g.getBoundingClientRect()}}
function giveWords(r,from,to,i){const say=w=>w.reduce((x,y,k)=>x+(k&&!glued(w[k-1].t,y.t)?' ':'')+y.t,''),w=r.words,parts=[[w.slice(0,from),r.spk],[w.slice(from,to+1),i],[w.slice(to+1),r.spk]].filter(p=>p[0].length);let id=nextId()
 const out=parts.map(([w,spk],k)=>({...r,id:k?id++:r.id,spk,words:w,text:say(w),br:!k&&r.br||undefined,s:k?w[0].s:r.s,e:k==parts.length-1?r.e:w.at(-1).e,flags:spk==r.spk?r.flags:r.flags.filter(f=>f=='words')}));D.rows.splice(D.rows.indexOf(r),1,...out)}
// Everything from one word up to the next change of speaker.
function giveFrom(r,from,i){const at=D.rows.indexOf(r),was=r.spk;let end=at+1;while(end<D.rows.length&&D.rows[end].spk==was)end++
 D.rows.slice(at+1,end).forEach(x=>setWho(x,i));if(from>0)giveWords(r,from,r.words.length-1,i);else setWho(r,i)}
const label=(r,a,b)=>{const q=r.words.slice(a,b+1).map(w=>w.t).join(' ');return'“'+see(q.length>26?q.slice(0,25)+'…':q)+'”'}
// The selected words, or the one the caret is in.
function target(){const p=picked();if(p)return p;const t=document.activeElement?.closest?.('.text');if(!t)return;const r=D.rows.find(r=>els.get(r.id)?.contains(t)),w=r&&wordAt(r,t);return w&&{r,from:r.words.indexOf(w),to:r.words.indexOf(w)}}
function give(p,i,rest){if(i==p.r.spk)return;const s=p.r.words[p.from]?.s,t=$('.text',els.get(p.r.id));if(t)t.dirty=false;$('.pill')?.remove()
 const say=rest?`${label(p.r,p.from,p.from)} and what follows`:label(p.r,p.from,p.to);change(()=>rest?giveFrom(p.r,p.from,i):giveWords(p.r,p.from,p.to,i))
 const n=D.rows.find(r=>r.spk==i&&r.words.some(w=>w.s==s));if(n)setCaret($('.text',els.get(n.id)),0);toast(`${say}: ${nameOf(i)}`)}
// Put a mark in place of words, or between two words when from > to.
function mute(r,from,to,what=INAUDIBLE){const w=r.words;if(!w.length){r.text=what;return}const s=w[from]&&from<=to?w[from].s:w[from-1]?.e??r.s,e=from<=to?w[to].e:w[from]?.s??r.e
 w.splice(from,to-from+1,{t:what,s,e:Math.max(e,s+40),p:1});for(let i=w.length-1;i>0;i--)if(w[i].t==what&&w[i-1].t==what){w[i-1].e=w[i].e;w.splice(i,1)}
 r.text=w.reduce((x,y,i)=>x+(i&&!glued(w[i-1].t,y.t)?' ':'')+y.t,'')}
// The selection, the word the caret is in, or the gap the caret is in. Otherwise a new line at the playing position.
function unheard(){const p=picked(),t=document.activeElement?.closest?.('.text'),r=p?p.r:t&&D.rows.find(r=>els.get(r.id)?.contains(t));if(!r)return newLine()
 let a=p?.from,b=p?.to;if(!p&&r.words.length){const n=caret(t);let q=0;a=r.words.length;b=a-1;for(let i=0;i<r.words.length;i++){if(i&&!glued(r.words[i-1].t,r.words[i].t))q++;const e=q+see(r.words[i].t).length;if(n<=q){a=i;b=i-1;break}if(n<e){a=b=i;break}q=e}}
 const box=$('.text',els.get(r.id));box.dirty=false;$('.pill')?.remove();change(()=>mute(r,a,b))}
function cantHear(r){const n=nextDue(r);change(()=>{const low=r.words.map(w=>w.p<.45&&/[\p{L}\p{N}]/u.test(w.t));if(low.some(Boolean)&&!r.flags.some(f=>f=='deep'||f=='recovered')){for(let i=low.length-1;i>=0;i--)if(low[i]){let a=i;while(a&&low[a-1])a--;mute(r,a,i);i=a}}else{r.text=INAUDIBLE;r.words=[]}r.done=true;focusRow=null});onward(n)}
function newLine(){if(!audio.src)return;const t=Math.round(now());audio.pause();document.activeElement?.blur();whoMenu($('.play'),{spk:-1},`Who can't be heard at ${clock(t)}?`,i=>{const id=nextId(),s=Math.max(0,t-1200);D.rows.push({id,s,e:Math.max(t,s+300),spk:i,text:INAUDIBLE,words:[],flags:[],done:true,guess:''});D.rows.sort((a,b)=>a.s-b.s);focusRow=null
  setTimeout(()=>{const e=els.get(id);e?.scrollIntoView({block:'center'});e?.animate([{background:'color-mix(in srgb,var(--focus) 26%,transparent)'},{background:'transparent'}],1200)})})}
function wordMenu(p,at){const sect=(title,rest)=>[h('div',{style:'padding:7px 10px 4px;font-weight:600'},title),D.speakers.map((s,i)=>i==p.r.spk?null:h('button',{style:col(i),role:'menuitem',onclick(){closeMenu();give(p,i,rest)}},h('i'),h('span.cut',{style:'max-width:200px'},s.name),h('span.key',i<9?(rest?'Alt Shift ':'Alt ')+(i+1):''))),
  h('button',{role:'menuitem',onclick(){closeMenu();ask('New speaker','Name',`Speaker ${D.speakers.length+1}`,v=>{D.speakers.push({name:v});give(p,D.speakers.length-1,rest)})}},'New speaker…')]
 const m=menu(at,[sect('Who says '+label(p.r,p.from,p.to)+'?',false),h('hr'),sect('From here to the next speaker',true),h('hr'),h('button',{role:'menuitem',onclick(){closeMenu();change(()=>mute(p.r,p.from,p.to))}},"Can't hear it: "+see(INAUDIBLE),h('span.key','Ctrl I')),h('button',{role:'menuitem',onclick(){closeMenu();change(()=>mute(p.r,p.from,p.to,OVER))}},'People talk over each other: '+see(OVER)),h('button',{role:'menuitem',title:'Goes after the first six times it is said',onclick(){closeMenu();bySound(p)}},'Spelled by sound: (sp)'),h('button',{role:'menuitem',onclick(){closeMenu();change(()=>{const w=p.r.words,l=w[p.to];w.splice(p.to+1,0,{t:'[sic]',s:l.e-1,e:l.e,p:1});p.r.text=spoken(w)})}},'Said this way: [sic]')]);m.onkeydown=e=>{const b=$$('button',m),i=b.indexOf(document.activeElement);if(e.key=='ArrowDown'||e.key=='ArrowUp'){e.preventDefault();b[(i+(e.key=='ArrowDown'?1:-1)+b.length)%b.length].focus()}}}
addEventListener('contextmenu',e=>{const t=e.target.closest?.('.text');if(!t||!D||e.shiftKey)return;let p=picked();if(!p||!els.get(p.r.id)?.contains(t)){const c=document.caretRangeFromPoint(e.clientX,e.clientY);if(!c)return;t.focus();getSelection().collapse(c.startContainer,c.startOffset);p=target()}if(p){e.preventDefault();$('.pill')?.remove();wordMenu(p,{left:e.clientX,bottom:e.clientY,top:e.clientY})}})
const spoken=w=>w.reduce((x,y,i)=>x+(i&&!glued(w[i-1].t,y.t)?' ':'')+y.t,'')
// A name written by its sound gets (sp) the first six times.
function bySound(p){const key=p.r.words.slice(p.from,p.to+1).map(w=>core(w.t).toLowerCase()).filter(Boolean);if(!key.length)return;let n=0,put=0
 change(()=>{for(const r of D.rows){if(n>=6||!counts(r))continue;const w=r.words;let touched=false;for(let i=0;i+key.length<=w.length&&n<6;i++){if(!key.every((k,j)=>core(w[i+j].t).toLowerCase()==k))continue;n++;const z=i+key.length-1,m=w[z].t.match(/^(.*?[\p{L}\p{N}])([^\p{L}\p{N}]*)$/u);i=z;if(/^\(sp\)/.test(w[z+1]?.t||''))continue
  for(const a of r.alts||[]){const x=altAt(r,a);if(x>=0&&a.n&&x<=z&&z<x+a.n-1)a.n++}w.splice(z+1,0,{t:'(sp)'+(m?m[2]:''),s:w[z].e-1,e:w[z].e,p:1});if(m)w[z].t=m[1];put++;touched=true;i++}if(touched)r.text=spoken(w)}})
 toast(put?`(sp) added ${put==1?'once':put+' times'}, after the first ${n==1?'one':n}`:'It is already there','Undo',()=>step(undo,redo))}
function pill(){$('.pill')?.remove();const p=picked();if(!p||$('.menu,dialog'))return;const b=h('button.main.pill',{onmousedown:e=>e.preventDefault(),onclick(){const at=b.getBoundingClientRect();b.remove();document.activeElement?.blur();const q=p.r.words.slice(p.from,p.to+1).map(w=>w.t).join(' ');whoMenu(at,p.r,`Who says “${q.length>26?q.slice(0,25)+'…':q}”?`,i=>giveWords(p.r,p.from,p.to,i))}},'Who said this?');document.body.append(b)
 b.style.left=Math.max(8,Math.min(innerWidth-b.offsetWidth-8,p.box.left+p.box.width/2-b.offsetWidth/2))+'px';b.style.top=(p.box.top>90?p.box.top-46:p.box.bottom+8)+'px'}
addEventListener('mouseup',e=>{if(!e.target.closest?.('.pill'))setTimeout(pill)});addEventListener('keyup',e=>{if(e.shiftKey||e.key=='Shift')pill()})
document.addEventListener('selectionchange',()=>{if(getSelection().isCollapsed)$('.pill')?.remove()});document.addEventListener('scroll',()=>$('.pill')?.remove(),true)
function setWho(r,i){r.spk=i;r.flags=r.flags.filter(f=>f!='speaker')}
function ask(title,label,value,fn){const i=h('input',{type:'text','aria-label':label,value,maxlength:'60',style:'width:100%;margin-top:14px'}),d=box('.small',h('form',{method:'dialog',onsubmit(){const v=i.value.trim();if(v)fn(v)}},h('h2',title),i,h('.end',h('button.line',{type:'button',onclick:()=>d.close()},'Cancel'),h('button.main','Save'))));i.select()}

function side(){const s=$('.side');if(!s)return;const y=s.scrollTop,talk=D.speakers.map((_,i)=>D.rows.filter(r=>r.spk==i).reduce((a,r)=>a+r.e-r.s,0)),all=talk.reduce((a,b)=>a+b,0)||1
 fill(s,h('.panel'+(only=='all'?'':'.k-'+only),h('section.todo',h('b'),h('p'),h('.bar2',h('i.meter'),h('span.sum.num')),h('button',{onclick(){live=null;this.textContent=='Go to the first one'?goTo(firstDue()):onward(nextDue())}},' ')),filters()),
  h('section.panel',h('h2','Speakers'),D.speakers.map((p,i)=>talk[i]||!/^Speaker \d+$/.test(p.name)?h('.person',{style:col(i)},h('i',i<9?String(i+1):''),h('input',{type:'text','aria-label':'Name of '+p.name,value:p.name,maxlength:'60',spellcheck:'false',onfocus(){this.select()},onkeydown(e){if(e.key=='Enter')this.blur()},onchange(){const v=this.value.trim();if(!v)return void(this.value=p.name);const o=D.speakers.findIndex((q,k)=>k!=i&&q.name.toLowerCase()==v.toLowerCase());if(o>=0)merge(i,o);else change(()=>D.speakers[i]={name:v})}}),h('small.num',Math.round(talk[i]/all*100)+'%'),h('i.share',{style:`--p:${talk[i]/all*100}%`}),
    h('button.bare.icon',{'aria-label':'More for '+p.name,onclick(){menu(this,[h('button',{onclick(){closeMenu();const r=D.rows.filter(r=>r.spk==i).sort((a,b)=>(b.e-b.s)-(a.e-a.s))[0];r&&hear(r)}},'Hear this voice'),...D.speakers.map((q,k)=>k!=i&&talk[k]?h('button',{style:col(k),onclick(){closeMenu();merge(i,k)}},h('i'),'Same person as '+q.name):null)])}},ico('more'))):null),
   D.mixed!=null&&talk[D.mixed]?h('.hint',h('p',`${nameOf(D.mixed)} may be two people with similar voices.`),h('div',h('button.line',{onclick(){relabel(D.speakers.length+1)}},'Separate them'),h('button.bare',{onclick(){change(()=>D.mixed=null)}},'No, one person'))):null,
   D.word?h('button.line',{onclick:whoIs},'Who is who'):h('button.line',{onclick(){recheck(this)}},'Wrong number of speakers?')),
  fixes.side(),
  h('section.panel',h('h2','File type'),h('select.wide',{'aria-label':'File type',onchange(){if(this.value=='\n'){this.value=house().name;return typeBox()}D.house=S.settings.house=this.value;api('settings',S.settings).catch(fail);save();draw(true)}},(S.settings.houses||[]).map(x=>h('option',{value:x.name,selected:x.name==house().name},x.name)),h('option',{value:'\n'},'Edit file types…')),h('p.soft.tiny',`Can't hear: ${see(INAUDIBLE)}`,h('br'),`Over talk: ${see(OVER)}`)),
  h('section.panel.keysbox',h('h2','Shortcuts'),h('.keys',h('b','Ctrl Space'),'Play or pause',h('b','Alt ← →'),'Back or forward 3 s',h('b','Alt 1–9'),'Give this word, or the selection, to that speaker',h('b','Alt Shift 1–9'),'Give it and what follows, up to the next speaker',h('b','Right-click'),'The same, as a menu',h('b','Ctrl S'),'Save. Once there is a Word file, it is updated too',h('b','Ctrl I'),`Write ${see(INAUDIBLE)} over this word or selection. While playing, add a line`,h('b','Enter'),'Split the line',h('b','Backspace'),'At the start, join lines',h('b','Ctrl Enter'),'Looks right, next',h('b','Alt ↑ ↓'),'Previous or next correction')));ahead();s.scrollTop=y}
async function merge(a,b){const x=nameOf(a),y=nameOf(b);if(await confirmBox('Same person?',`Every line by ${x} will be given to ${y}.`,'Combine'))change(()=>{D.rows.forEach(r=>{if(r.spk==a)r.spk=b;if(r.spk>a)r.spk--});D.speakers.splice(a,1)});else side()}
async function relabel(n){closeMenu();await save.now();try{await api('relabel',{doc:D,speakers:n});working()}catch(e){fail(e)}}
function recheck(at){const go=relabel;menu(at,[h('div',{style:'padding:7px 10px;max-width:250px;color:var(--soft)'},'How many people speak? The words and your edits stay. Who said each line is worked out again.'),h('button',{onclick:()=>go(0)},'Not sure'),[1,2,3,4,5,6,7,8,9,10].map(n=>h('button',{onclick:()=>go(n)},count(n,'person','people')))])}

// Checking only moves forward: from the line being checked, or else from the playing position.
const atRow=()=>{const r=focusRow&&D.rows.find(r=>r.id==focusRow),t=now();return r&&(!audio.src||wanted||t>=Math.min(r.s,...(r.alts||[]).map(a=>a.s-900))-900&&t<=Math.max(r.e,...(r.alts||[]).map(a=>a.e+500))+900)?r:null}
const from=()=>{const t=now(),i=D.rows.findIndex(r=>r.s>=t-300);return i<0?D.rows.length:i}
function nextDue(after=atRow()){return D.rows.slice(after?D.rows.indexOf(after)+1:from()).find(r=>todo(r).length)||null}
function goTo(r){if(!r)return;typed=view=live=null;late=[];const was=focusRow;focusRow=r.id;els.has(r.id)?lines(was,r.id):draw(true);const e=els.get(r.id);ahead();e.scrollIntoView({block:'center'});hear(r)}
const firstDue=()=>D.rows.find(r=>todo(r).length)
function onward(n){if(live)return stay();if(n)return goTo(n);audio.pause();firstDue()?toast('Nothing more to check from here on','Go to the first one',()=>goTo(firstDue())):toast('Nothing left to check')}
function right(r){if(typed?.r==r&&typed.a&&typed.a.kind!='who')return typedNext(r);typed=null;const v=view?.r==r?view:null;view=null;if(v&&settled(r,v.a))return onward(todo(r).length?r:nextDue(r));const a=v?v.a:openAlt(r);if(a)return settle(r,a);const n=nextDue(r);change(()=>{if(openAll(r))r.flags=['ask'];else r.done=true;if(!todo(r).length)focusRow=null},r);!live&&todo(r).length?goTo(r):onward(n)}
/* Listening from start to end: each place opens by itself when the recording gets there, and nothing jumps. */
let live=null,late=[]
const when=x=>x.a?Math.max(x.r.s-400,x.a.s):x.r.s
// Hands are at work: something is being typed, or the bar is about to be clicked.
let hands=0
const busyHands=()=>live&&$('.why:hover')||$('.menu')||$('.text:focus')&&performance.now()-hands<1500
addEventListener('keydown',e=>{if(!e.ctrlKey&&!e.altKey&&!/^(Control|Alt|Shift|F\d+)$/.test(e.key))hands=performance.now()},true)
function reach(t){const was=reach.t;reach.t=t;if(stopAt||was==null||t<=was||t-was>1500||$('dialog'))return
 // What came up while typing opens as soon as the hands rest.
 if(late.length&&!live&&!busyHands()){let x;while(x=late.shift())if(D.rows.includes(x.r)&&!settled(x.r,x.a)&&shown(x.r,x.a))return pop(x)}
 let i=D.rows.length-1;for(let a=0,b=i;a<=b;){const m=a+b>>1;if(D.rows[m].s<=t+400){i=m;a=m+1}else{b=m-1;i=b}}
 const hits=[];for(let k=Math.max(0,i-6);k<=i;k++)for(const x of todo(D.rows[k])){const w=when(x);if(w>was&&w<=t)hits.push(x)}if(!hits.length)return
 // Not while something is being typed or about to be clicked.
 if(busyHands())late.push(...hits);else{late=hits.slice(1);pop(hits[0])}}
function pop(x){if(live&&view?.r==x.r&&view.a==x.a)return;const was=focusRow;typed=null;live=true;view={r:x.r,a:x.a};focusRow=x.r.id;fixes.on=null;lines(was,focusRow);ahead()}
function stay(){const was=focusRow;typed=view=null;focusRow=null;let x;while(x=late.shift())if(D.rows.includes(x.r)&&!settled(x.r,x.a)&&shown(x.r,x.a)){lines(was);return pop(x)}if(was)lines(was);ahead()}
// The count follows the recording: what is behind you is no longer in the big number.
function ahead(){const b=$('.todo');if(!b||!D)return;const f=atRow(),k=f?D.rows.indexOf(f):from(),sum=l=>l.reduce((a,r)=>a+todo(r).length,0),all=sum(D.rows),n=sum(D.rows.slice(k)),old=all-n,one={word:'word',miss:'missing place',who:'speaker',stop:'full stop'}[only],some=(n,t)=>n.toLocaleString()+(one?` ${one}${n==1?'':'s'}`:'')+t
 b.classList.toggle('clear',!all);const[t,p,go]=[$('b',b),$('p',b),$('button',b)];go.hidden=!all
 const say=!all?[one?`No more ${one}s to check`:'Nothing left to check',only=='all'?'Give the whole recording a last listen before you rely on it.':'The other kinds may still have some.','']:n?[some(n,' to check'),old?`From here to the end. ${count(old,'earlier one')} not checked.`:'Press Play to meet them as you listen, or jump from one to the next.',f&&todo(f).length?'Skip to the next one':'Check the next one']:['None left from here',`${count(old,'earlier one')} not checked.`,'Go to the first one']
 const done=number.all-all;say.push(number.all?`${Math.max(0,done).toLocaleString()} of ${number.all.toLocaleString()} done`:'')
 $('.bar2',b).hidden=!number.all;$('.meter',b).style.setProperty('--p',Math.max(0,done)/Math.max(1,number.all)*100+'%')
 ;[t,p,go,$('.sum',b)].forEach((e,i)=>{if(e&&e.textContent!=say[i])e.textContent=say[i]})}
function filters(){const n={all:0,word:0,miss:0,who:0,stop:0},has={};for(const r of D.rows){const l=openOnes(r);n.all+=l.length;for(const x of l)for(const k of kinds(r,x.a))n[k]++;asked(r).forEach(a=>has[kinds(r,a)[0]]=1);if(r.flags.some(f=>f!='ask'))kinds(r).forEach(k=>has[k]=1)}
 const l=KINDS.filter(([k])=>k=='all'||has[k]);if(l.length<3&&only=='all')return null
 return h('section.kinds',{role:'radiogroup','aria-label':'Which corrections to show'},l.map(([k,t])=>h('button.kind.k-'+k,{role:'radio','aria-checked':String(k==only),onclick:()=>show(k)},h('i'),h('span',t),h('b.num',n[k].toLocaleString()))))}
function hear(r,a=openAlt(r)){if(live){const was=audio.paused;playFrom(Math.max(0,a?a.s-1500:r.s-400));if(!was)return}else playFrom(Math.max(0,a?a.s-1500:r.s-400));stopAt=a?a.e+1200:r.e+500;if(wanted)wanted[1]=stopAt}

/* ---------- Checking a transcript somebody else made ---------- */
const cutq=(x,n=46)=>{x=see(x).replace(/[,.;:]+$/,'');return'“'+(x.length>n?x.slice(0,n-1)+'…':x)+'”'}
const altAt=(r,a)=>r.words.findIndex(w=>w.s==a.at)
const isOpen=(r,a)=>!a.done&&(a.kind=='who'||(a.kind=='ask'||a.kind=='stop')&&altAt(r,a)>=0)
const openAll=r=>(r.alts||[]).find(a=>isOpen(r,a))
const openAlt=r=>(r.alts||[]).find(a=>isOpen(r,a)&&shown(r,a))
// After typing: a place whose word is gone has been dealt with.
const stillOpen=r=>{for(const a of r.alts||[])if((a.kind=='ask'||a.kind=='stop')&&(a.mine||altAt(r,a)<0))a.done=true;return!!openAll(r)}
// The line that is being checked and was typed in: what the user wrote is the answer, and there is a way on.
let typed=null
function typedBar(r){const a=typed.a,free=!a||a.mine||a.done,say=free?'':a.say;if(a?.kind=='stop'&&!free)return h('.why.k-stop',h('span','You edited this line. The full stop is still in question.'),h('button',{onclick:()=>settle(r,a,a.say)},stopSay(a.say)),h('button.yes',{title:'Ctrl+Enter',onclick:()=>typedNext(r)},'Done, next'));return h('.why'+(a?tint(r,a):''),h('span',free?'Changed by you. Your words are used.':say?`You edited this line. Here I hear ${cutq(say,70)}.`:`You edited this line. I don't hear ${cutq(altText(r,a),70)} here.`),h('button',{onclick:()=>hear(r,a||undefined)},'Listen again'),free?null:h('button',{onclick:()=>settle(r,a,say)},say?'Use '+cutq(say,24):'Remove it'),h('button.yes',{title:'Ctrl+Enter',onclick:()=>typedNext(r)},'Done, next'))}
function typedNext(r){const a=typed.a,n=nextDue(r);if(a)a.done=true;const more=stillOpen(r);typed=view=null;if(!more){r.flags=r.flags.filter(f=>f!='ask');r.done=true}else if(r.flags.some(f=>f!='ask'))r.flags=['ask'];const on=!live&&todo(r).length>0;if(!on)focusRow=null;lines(r.id);side();V.draw();save();on?hear(r):onward(n)}
const altText=(r,a)=>{const i=altAt(r,a);return i<0?'':r.words.slice(i,i+a.n).map(w=>w.t).join(' ')}
function putWords(r,a,say){let i=altAt(r,a);if(i<0)return;const old=r.words.slice(i,i+a.n),t=say.split(' ').filter(Boolean);if(!a.n&&!a.before)i++
 const s=old[0]?.s??Math.max(a.s,(r.words[i-1]?.s??-1)+1),e=Math.max(s+t.length*2,old.at(-1)?.e??a.e),d=(e-s)/Math.max(1,t.length);r.words.splice(i,a.n,...t.map((x,k)=>({t:x,s:Math.round(s+d*k),e:Math.round(s+d*(k+1)),p:1})))
 a.n=t.length;if(t.length){a.at=s;a.before=false}else if(r.words.length){a.before=i<1;a.at=r.words[Math.max(0,i-1)].s}r.text=r.words.map(w=>w.t).join(' ')||INAUDIBLE}
// The word after a full stop that goes, or comes back, changes its first letter. Ums get their commas.
const UM=/^(um+|uhm|uh+|erm?|ah|eh|hm+|mm+)$/i
function follow(r,a,say){if(a.kind=='stop'||a.kind=='fixed'||a.kind=='back'){const i=altAt(r,a)+a.n,x=i<r.words.length?r:D.rows[D.rows.indexOf(r)+1],w=x==r?r.words[i]:x?.spk==r.spk?x?.words[0]:null;if(w&&say&&!/^[[(]/.test(w.t)){const t=/[.?!]$/.test(say)?recase(w.t,true):a.next&&core(a.next).toLowerCase()==core(w.t).toLowerCase()?w.t.replace(core(w.t),core(a.next)):w.t;if(t!=w.t){w.t=t;x.text=spoken(x.words)}}
   const s=D.rows.indexOf(r);for(let k=s;k<D.rows.length&&D.rows[k].spk==r.spk;k++)flow.delete(D.rows[k].id)}
 if(a.kind=='ask')commas(r)}
function commas(r){if(D.language&&D.language!='en')return;const w=r.words;for(let i=0;i<w.length;i++){const c=core(w[i].t);if(!UM.test(c)||/^[[(]/.test(w[i].t)||c.length>1&&c==c.toUpperCase()||/^mm$/i.test(c)&&/\d$/.test(w[i-1]?.t||''))continue;const p=w[i-1],n=w[i+1];if(n&&/^(huh|oh)$/i.test(core(n.t)))continue;if(p&&p.t!='-'&&!/[.?!,;:\])]$/.test(p.t))p.t+=',';if(n&&n.t!='-'&&/[\p{L}\p{N}]$/u.test(w[i].t))w[i].t+=','}if(w.length)r.text=spoken(w)}
// One place is settled: take what was heard, or (say == null) keep the text.
function settle(r,a,say=null){const n=nextDue(r);typed=view=null;change(()=>{for(const x of r.alts||[])if(x.mine)x.done=true;if(say!=null){if(a.kind=='who'){const i=D.speakers.findIndex(s=>s.name==say);if(i>=0)r.spk=i}else{if(!a.was)a.was=altText(r,a);putWords(r,a,say);follow(r,a,say)}}a.done=true;if(!openAll(r)){r.flags=r.flags.filter(f=>f!='ask');if(!r.flags.length)r.done=true}if(!todo(r).length)focusRow=null},r)
 if(live)return stay();if(todo(r).length){lines(r.id);hear(r)}else onward(n)}
const stopSay=x=>/ -$/.test(x)?'Write “ - ”':/\?$/.test(x)?'Use “?”':/,$/.test(x)?'Use a comma':'No full stop'
function altBar(r,a){const was=altText(r,a),again=h('button',{onclick:()=>hear(r,a)},'Listen again'),yes=(t,say)=>h('button.yes',{title:say==null?'Ctrl+Enter':'',onclick:()=>settle(r,a,say)},t),no=(t,say=null)=>h('button',{title:say==null?'Ctrl+Enter':'',onclick:()=>settle(r,a,say)},t)
 if(a.kind=='stop'){const i=altAt(r,a),x=r.words[i+1]||(D.rows[D.rows.indexOf(r)+1]?.spk==r.spk?D.rows[D.rows.indexOf(r)+1].words[0]:null);return h('.why.k-stop',h('span',/\?$/.test(a.say)?`This sounds like a question: “…\u2060${was}”`:x?`Does the sentence really end here? “…\u2060${was} ${see(x.t)}…”`:`Cut off here? “…\u2060${was}”`),again,no('Keep it'),a.or?no(stopSay(a.or),a.or):null,yes(stopSay(a.say),a.say))}
 if(a.kind=='who')return h('.why.k-who',h('span',`The transcript gives this to ${nameOf(r.spk)}. It sounds like ${a.say}.`),again,no('Keep '+nameOf(r.spk)),yes('Change to '+a.say,a.say))
 if(a.word)return h('.why.k-word',h('span',`Changed in both. Here: ${was?cutq(was,70):'nothing'}. In Word: ${a.say?cutq(a.say,70):'nothing'}.`),again,no(was?'Keep '+cutq(was,24):'Leave it out'),yes(a.say?'Use '+cutq(a.say,24):'Remove it',a.say))
 const or=a.or?no('Use '+cutq(a.or,24),a.or):null
 if(!a.n)return h('.why.k-miss',h('span',h('b','Possible missing words: '),cutq(a.say,90)),again,or,no('Leave it out'),yes('Add it',a.say))
 if(!a.say)return h('.why.k-word',h('span',`I don't hear ${cutq(was,90)} on the recording.`),again,or,no('Keep it'),yes('Remove it',''))
 return h('.why.k-word',h('span',`Written: ${cutq(was,70)}. I hear ${cutq(a.say,70)}.`),again,or,no('Keep '+cutq(was,24)),yes('Use '+cutq(a.say,24),a.say))}

const fixes={on:null,all:()=>D.rows.flatMap(r=>(r.alts||[]).filter(a=>a.kind=='fixed'&&(altAt(r,a)>=0)).map(a=>({id:r.id,a}))),
 go(step=1){const l=fixes.all(),i=fixes.on?l.findIndex(x=>x.a==fixes.on.a):-1,n=l[i<0?0:i+step];fixes.on=n||null;focusRow=null;draw(true);if(!n){audio.pause();toast('That was the last correction');return}els.get(n.id).scrollIntoView({block:'center'});hear(D.rows.find(r=>r.id==n.id),n.a)},
 bar(r){const a=(r.alts||[]).find(x=>x.at==fixes.on.a.at&&x.s==fixes.on.a.s&&x.kind=='fixed');if(!a)return null;fixes.on.a=a;const now=altText(r,a);return h('.why.did',h('.cno.num',h('button.bare.icon',{'aria-label':'Previous change',title:'Previous change',disabled:a.no<2,onclick:()=>fixes.go(-1)},ico('back')),h('b',`Change ${a.no} of ${number.fixed}`),h('button.bare.icon',{'aria-label':'Next change',title:'Next change',disabled:a.no>=number.fixed,onclick:()=>fixes.go()},ico('on'))),h('span',a.was?now?`Changed ${cutq(a.was)} to ${cutq(now)}.`:`Removed ${cutq(a.was)}.`:`Added ${cutq(now)}.`),h('button',{onclick:()=>hear(r,a)},'Listen again'),h('button',{onclick(){const l=fixes.all(),n=l[l.findIndex(x=>x.a==a)+1];change(()=>{const um=!a.was&&UM.test(core(now)),i=altAt(r,a);putWords(r,a,a.was);if(um&&i>0)r.words[i-1].t=r.words[i-1].t.replace(/,$/,'');follow(r,a,a.was);r.text=spoken(r.words)||r.text;a.kind='back'});fixes.on=n||null;if(n){draw(true);els.get(n.id).scrollIntoView({block:'center'});hear(D.rows.find(r=>r.id==n.id),n.a)}else draw(true)}},'Put it back'),h('button.yes',{onclick:()=>fixes.go()},'Next'))},
 side(){const n=fixes.all().length,sp=D.spelled||[],u=[...new Map(sp.map(p=>[p.join(),p])).values()];if(!n&&!sp.length)return null
  return h('section.panel',h('h2','Changed for you'),n?h('button.line',{onclick(){fixes.on=null;fixes.go()}},`Look through ${count(n,'correction')}`):null,sp.length?h('button.line',{onclick(){box('.small',h('div',h('h2','UK spelling'),h('p.soft',u.map(p=>`${p[0]} → ${p[1]}`).join(', ')),h('.end',h('button.main',{onclick(){this.closest('dialog').close()}},'Done'))))}},`UK spelling: ${count(sp.length,'word')}`):null)}}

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

/* The Word file. The first time the user says where it goes; after that it is written over. */
let kept=null,form=''
function wordButton(){const b=$('.keep');if(!b||!D)return;const again=kept&&h('button.main',{title:`Writes your changes into “${kept.file}” (Ctrl+S)`,onclick:()=>saveOver()},'Update Word file')
 fill(b,again,again?h('button.line.icon',{'aria-label':'Other ways to save',title:'Other ways to save',onclick(){D.word||form?menu(this,[h('button',{onclick(){closeMenu();saveWord()}},'Save as a new Word file…'),formButton()]):exportMenu(this)}},ico('down')):D.word||form?h('button.main',{onclick:()=>saveWord()},'Save Word file'):h('button.main',{onclick(){exportMenu(this)}},'Export',ico('down')))}
const keptNow=async()=>{const q=await api('seat',{id:D.id}).catch(()=>null);kept=q?.file?q:null;form=q?.form||'';wordButton()}
// Changes made in Word. Word writes its file when it is saved there; then only what changed comes here.
const back={on:false,
 // Everything that was saved in Word is here. Called before the file is written over, so it does not wait for resting hands.
 async all(){const d=D;for(let i=0;i<40;i++){await back.look(true);if(D!=d||!kept)return false;const q=await api('word-back',{id:d.id}).catch(()=>null);if(q&&!q.new&&!back.on)return true;await new Promise(r=>setTimeout(r,100))}return false},
 async look(now){if(!D||!kept||back.on||!now&&(saveOver.on||$('.text:focus')?.dirty&&performance.now()-hands<1500))return;back.on=true;const d=D
 try{const q=await api('word-back',{id:d.id});if(!q.new||D!=d)return;const at=JSON.stringify(d.rows),r=await api('word-back',{id:d.id,doc:d});if(!r.new||D!=d||JSON.stringify(d.rows)!=at)return
  const t=document.activeElement?.closest('.text'),i=t&&D.rows.find(x=>els.get(x.id)?.contains(t))?.id,k=t?caret(t):0;t?.blur();if(r.n){change(()=>{D.rows=r.rows;D.speakers=r.speakers;number()});const e=i!=null&&els.get(i);if(e)setCaret($('.text',e),k)}else t?.focus();await api('word-back',{id:d.id,took:r.stamp,left:r.left})
  const asks=D.rows.flatMap(r=>(r.alts||[]).filter(a=>a.word&&!a.done)).length;if(r.n)toast(`${count(r.n,'change')} from Word${asks?`. ${count(asks,'place')} changed in both: see the corrections`:''}`,'Undo',()=>step(undo,redo))
 }catch{}finally{back.on=false}}}
setInterval(()=>back.look(),1000)
const writeOver=()=>D.word||form?api('save-word',{doc:D,again:true}):api('export',{doc:D,kind:'docx',times:kept.times,again:true})
/* The file is open in Word. Ctrl+S asks Word to save it, close it for a moment and show it again with the new text.
   If Word does not do that, the file is written when it is closed there, also from the first page or after a new start. */
const held={n:1,on:false,async look(){if(!held.n||held.on||saveOver.on)return;held.on=true;try{const q=await api('word-due');held.n=q.waiting;for(const x of q.done){toast(`“${x.name}” is updated.${copied(x)}`,'Show file',()=>api('reveal'));if(D?.id==x.id)await keptNow()}
  if(D&&kept&&q.changed.includes(D.id)&&await back.all()){await save.now();const r=await writeOver();if(r.saved){toast(`“${r.saved}” is updated`);await keptNow()}}}catch{}finally{held.on=false}}}
setInterval(()=>held.look(),2000)
// True: written. The changes typed in Word are saved there first and taken over here.
async function throughWord(d){let shut=false;try{shut=(await api('word-shut',{id:d.id})).shut;if(D!=d||!await back.all())return
  await save.now();const r=await writeOver();return r.saved&&r}catch{}finally{if(shut)await api('word-again').catch(()=>{})}}
// Something from Word found no place here: then the file as it was is kept beside the new one.
const copied=r=>r.copy?` Some changes from Word found no place here, so the file as it was is kept as “${r.copy}”.`:''
async function saveOver(){if(saveOver.on||!D||!kept)return;saveOver.on=true;const d=D;try{await back.all();if(D!=d)return;
 await save.now();mark('Saving the Word file…');let r=await writeOver();const open=r.open&&r.name;if(open){held.n=1;r=await throughWord(d)||{};if(D!=d)return}mark('Saved')
 if(r.saved)toast(`Saved, also in ${r.saved}.${copied(r)}`,'Show file',()=>api('reveal'));else if(open)toast(`Saved. “${open}” is open in Word and is updated when you close it there.`);await keptNow()}catch(e){if(D==d){mark('Saved');fail(e,'The Word file was not updated')}}finally{saveOver.on=false}}
// Ctrl+S never asks anything.
async function saveAll(){const t=document.activeElement;if(kept)return saveOver();await save.now();if(!save.q.size)toast('Saved in Verbatim');t?.focus?.()}
async function saveWord(){if(D.fresh&&nameless()&&!await confirmBox('Some speakers have no name yet','They would be written as “Speaker 1” and so on.','Save anyway'))return whoIs();const n=D.rows.reduce((a,r)=>a+openOnes(r).length,0)
 if(n&&!await confirmBox(`${n.toLocaleString()} not checked`,(D.word?'Those places are saved the way the transcript had them.':'Those places are saved as they are now.')+' Lines that were missing are left out.','Save anyway'))return
 try{await save.now();const r=await api('save-word',{doc:D});if(r.saved){toast(`Saved ${r.saved}. Ctrl+S now updates it.`,'Show file',()=>api('reveal'));await keptNow()}}catch(e){fail(e,'The Word file could not be saved')}}

/* The Word template of this transcript alone. It only matters when the Word file is written, so it can change at any time. */
const formButton=()=>h('button',{onclick(){closeMenu();formBox().catch(fail)}},'Word template…')
async function formBox(){const id=D.id,usual=await api('template-info').catch(()=>({name:''}));let t=await api('form',{id});const d=box('',h('div')),got=async x=>{t=x;await keptNow();draw()},place=()=>placeBox(t,got,x=>api('form-place',{id,...x}))
 const save=fn=>async()=>{d.close();await fn()},draw=()=>{const ok=t.name&&t.plan;fill(d,h('h2','Word template'),h('p','The layout of the Word file for this transcript. Nothing is listened to again, and your words and corrections stay as they are.'),
  h('.set',h('div',h('b',t.name||(D.word&&!D.fresh?'The layout of the file you checked':D.word&&usual.name?usual.name:'A plain Word document')),h('small',!t.name?'Used now.':ok?'Used for this transcript only.':'Show where the transcript goes.')),h('div.two',h('button.line',{async onclick(){try{const r=await api('form-pick',{id});if(r.cancelled)return;await got(r);place()}catch(e){fail(e,'This template cannot be used')}}},'Choose template'),t.name?h('button.line',{onclick:place},ok?'See result':'Show where'):null)),
  t.name?h('button.bare',{async onclick(){try{await got(await api('form-off',{id}))}catch(e){fail(e)}}},'Stop using it'):null,
  h('.end',h('button.bare',{onclick:()=>d.close()},'Close'),t.name&&!ok?null:kept?[h('button.line',{onclick:save(()=>t.name||D.word?saveWord():api('export',{doc:D,kind:'docx'}).then(keptNow))},'Save as a new file'),h('button.main',{onclick:save(saveOver)},'Update Word file')]:h('button.main',{onclick:save(()=>t.name||D.word?saveWord():api('export',{doc:D,kind:'docx'}).then(keptNow))},'Save Word file')))};draw()}

async function proofBox(p={}){S=await api('state');const s=S.settings,base=x=>x.split(/[\\/]/).pop();let t=await api('template-info').catch(()=>({name:''})),paste=false,use=!!t.name;const d=box('',h('div')),put=()=>api('settings',s).catch(fail)
 const ready=()=>(p.word||p.text?.trim())&&(p.id||p.path)&&(!use||t.plan)
 const slot=(i,title,text,full,...b)=>h('.slot2'+(full?'.full':''),h('span.tile'+(i=='page'?'.page':''),ico(full?'ok':i)),h('b',title),h('small',{title:full?text:null},text),h('.two',b))
 // Files can be dropped on this window too.
 proofBox.on=l=>{for(const f of l)if(/\.(docx?|txt)$/i.test(f)){p.word=f;p.text='';paste=false}else{p.path=f;p.id=null}draw()};d.addEventListener('close',()=>proofBox.on=null)
 const draw=()=>{const plain=paste||/\.txt$/i.test(p.word||'');fill(d,h('h2','Check a transcript'),h('p.soft','Verbatim compares it with the recording, corrects small mistakes, asks you about the rest and saves a Word file. The original is not changed.'),
  h('.slots',slot('page','Transcript',p.word?base(p.word):paste?(p.text?.trim()?'Pasted text':'Paste the text below.'):'A Word file, a text file, or pasted text.',p.word||p.text?.trim(),h('button.line',{async onclick(){const r=await api('pick',{word:true}).catch(fail);if(r?.path){p.word=r.path;p.text='';paste=false;draw()}}},p.word?'Change':'Choose file'),h('button.line',{onclick(){paste=true;p.word=null;draw();$('textarea',d).focus()}},'Paste text')),
   slot('wave','Recording',p.id?p.name:p.path?base(p.path):'The audio or video it was made from.',p.id||p.path,h('button.line',{async onclick(){const r=await api('pick').catch(fail);if(r?.path){p.path=r.path;p.id=null;draw()}}},p.id||p.path?'Change':'Choose file'))),
  paste?h('textarea',{rows:'7',placeholder:'Speaker A: …','aria-label':'Transcript text',oninput(){p.text=this.value;$('.main',d).disabled=!ready()}},p.text||''):null,
  h('.set',h('div',h('b','Word template'),h('small',!use?(t.name?`Not used. ${t.name} is remembered.`:plain||!p.word?'None chosen. The result is a plain Word document.':'None chosen. The Word file keeps its own layout.'):t.plan?`${t.name}. Used every time until you change it.`:`${t.name}: show where the transcript goes.`)),h('div.two',t.name?h('button.line',{onclick(){use=!use;draw()}},use?"Don't use":'Use it'):null,h('button.line',{async onclick(){try{const r=await api('template');if(r.cancelled)return;t=r;use=true;S=await api('state');Object.assign(s,S.settings);draw();placeBox(t,x=>{t=x;draw()})}catch(e){fail(e,'This template cannot be used')}}},t.name?'Change':'Choose template'),use&&t.name?h('button.line',{onclick:()=>placeBox(t,x=>{t=x;draw()})},t.plan?'See result':'Show where'):null)),
  h('label.set',h('div',h('b','Keep every “um” and repeated word'),h('small','Turn off for a cleaned-up transcript.')),h('input',{type:'checkbox',checked:s.strict,onchange(){s.strict=this.checked;put()}})),
  h('label.set',h('div',h('b','UK spelling'),h('small','Colour, centre, realise.')),h('input',{type:'checkbox',checked:s.uk,onchange(){s.uk=this.checked;put()}})),
  h('.end',h('button.bare',{onclick:()=>d.close()},'Cancel'),h('button.main',{disabled:!ready(),async onclick(){this.disabled=true;try{const q={word:p.word,text:paste?p.text:'',id:p.id,path:p.path,language:lang,speakers:people,template:use};let r=await sent(api('proof',q));if(r.open&&!await confirmBox('You checked this before','Open that check again, or start a new one? A new one replaces it.','Start again')){d.close();return open(r.open)}if(r.open)r=await sent(api('proof',{...q,again:true}));d.close();if(r.setup)return setup();leave();working()}catch(e){if(e.message!='stopped')fail(e,'The check could not start');this.disabled=false}}},'Start')))};draw()}
// Where in the template does the transcript go, and how will it look?
function placeBox(t,done,put=x=>api('template-place',x)){const d=box('',h('div'));let a=null
 const draw=()=>fill(d,h('h2','Your template'),t.plan&&t.result&&a==null?h('div',h('p.soft','This is how a question and an answer will look.'),h('.paper',t.result.map(x=>h('p',x||'\u00a0'))),h('.end',h('button.bare',{onclick(){a=-1;draw()}},'The transcript goes somewhere else'),h('button.main',{onclick:()=>d.close()},'Looks right')))
  :h('div',h('p.soft',a>=0&&a!=null?'Now click the last line to replace. It can be the same line.':'Click the first line that the transcript should replace, such as a sample question.'),h('.paper.pick',t.lines.map(([i,x])=>h('button',{class:i==a?'on':'',async onclick(){if(a==null||a<0){a=i;draw()}else{try{t=await put({first:a,last:i});a=null;done(t);draw()}catch(e){fail(e)}}}},x||'(empty line)'))),h('.end',h('button.bare',{onclick:()=>d.close()},'Close'))));draw()}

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
function find(){const sh=$('.sheet');if($('.find'))return $('.find input').select();let hits=[],at=-1
 const q=h('input',{type:'text',placeholder:'Find','aria-label':'Find'}),w=h('input',{type:'text',placeholder:'Replace with','aria-label':'Replace with'}),n=h('span.soft.num',{style:'min-width:86px',role:'status'})
 const rx=()=>new RegExp(q.value.replace(/[.*+?^${}()|[\]\\]/g,'\\$&'),'giu'),H=window.CSS?.highlights
 const range=x=>{const t=$('.text',els.get(x.id));if(!t)return null;const g=document.createRange(),k=document.createTreeWalker(t,4);let c,p=0,on=false;while(c=k.nextNode()){if(!on&&x.at<p+c.length){g.setStart(c,x.at-p);on=true}if(on&&x.at+x.len<=p+c.length){g.setEnd(c,x.at+x.len-p);return g}p+=c.length}return null}
 const seek=()=>{hits=q.value?D.rows.flatMap(r=>[...see(r.text).matchAll(rx())].filter(m=>m[0]).map(m=>({id:r.id,at:m.index,len:m[0].length}))):[]}
 const tell=()=>n.textContent=!q.value?'':!hits.length?'Not found':at<0?count(hits.length,'time'):`${(at+1).toLocaleString()} of ${hits.length.toLocaleString()}`
 // Colour only: the text itself is not touched.
 const paint=find.paint=()=>{if(!H)return;H.delete('find');H.delete('find-at');if(!bar.isConnected)return;const l=hits.slice(0,5000).map(range).filter(Boolean);if(l.length)H.set('find',new Highlight(...l));const g=at>=0&&hits[at]&&range(hits[at]);if(g){const k=new Highlight(g);k.priority=1;H.set('find-at',k)}}
 const run=()=>{seek();at=-1;tell();paint()}
 const go=d=>{const was=hits[at];seek();if(!hits.length){at=-1;tell();paint();return}
  if(was){const i=D.rows.findIndex(r=>r.id==was.id),k=hits.findIndex(x=>x.id==was.id&&x.at==was.at);at=k>=0?(k+d+hits.length)%hits.length:Math.max(0,hits.findIndex(x=>D.rows.findIndex(r=>r.id==x.id)>=i))}
  else{const top=sh.getBoundingClientRect().top+60,k=hits.findIndex(x=>els.get(x.id).getBoundingClientRect().bottom>top);at=k<0?0:k}
  els.get(hits[at].id).scrollIntoView({block:'center'});tell();paint()}
 q.oninput=run;q.onkeydown=e=>{if(e.key=='Enter'){e.preventDefault();go(e.shiftKey?-1:1)}}
 const close=()=>{bar.remove();paint();find.paint=null}
 const bar=h('.find',{onkeydown(e){if(e.key=='Escape'){close();e.stopPropagation()}}},q,n,h('button.line.icon',{'aria-label':'Previous',title:'Previous (Shift+Enter)',onclick:()=>go(-1)},ico('back')),h('button.line.icon',{'aria-label':'Next',title:'Next (Enter)',onclick:()=>go(1)},ico('on')),w,h('button.line',{onclick(){seek();if(!hits.length)return tell();const k=hits.length,ids=new Set(hits.map(x=>x.id));change(()=>D.rows.forEach(r=>{if(!ids.has(r.id))return;r.text=hide(see(r.text).replace(rx(),()=>w.value))||INAUDIBLE;retime(r)}));toast('Replaced '+count(k,'time'),'Undo',()=>step(undo,redo));run()}},'Replace all'),h('button.bare.icon',{'aria-label':'Close find',onclick:close},ico('x')))
 bar.stop=close;sh.prepend(bar);q.focus()}

// Everything that follows from the words alone: commas around um and uh, dashes, capitals, full stops.
const tidied=r=>[r.n?`${count(r.n,'place')} put into the house style`:'',r.gone?`${count(r.gone,'wrong full stop')} removed`:'',r.ask?`${count(r.ask,'full stop')} to check`:''].filter(Boolean).join(', ')
const tidyButton=()=>h('button',{async onclick(){closeMenu();const d=D,at=undo.length;try{await save.now();toast('Reading through the text…');const r=await api('tidy',{doc:d});if(D!=d||undo.length!=at)return;if(!(r.n+r.gone+r.ask))return toast('The text is already in the house style');change(()=>{D.rows=r.rows;D.style=r.style;number()});toast(tidied(r),'Undo',()=>step(undo,redo))}catch(e){fail(e)}}},'Tidy up commas, dashes and full stops')
/* Kinds of files and their marks. */
function typeBox(){const s=S.settings,l=(s.houses||[]).map(x=>({...x,was:x.name})),d=box('',h('div')),names=()=>{const n=l.map(x=>x.name.trim());return n.every(Boolean)&&new Set(n).size==n.length}
 const paint=()=>{fill(d,h('h2','File types'),h('p','Each kind of file has its own way to write what cannot be heard. The marks change at once in every transcript of that type.'),l.map((x,i)=>{const f=(k,t,p)=>h('label.fld',t,h('input',{type:'text',value:x[k],placeholder:p,maxlength:'60',spellcheck:'false',oninput(){x[k]=this.value;$('.main',d).disabled=!names()}}));return h('.type',f('name','Name','Such as the name of the client'),f('unclear',"Can't be heard",'.. .. .. . .. .'),f('over','People talk over each other','(over talk)'),l.length>1?h('button.bare',{onclick(){l.splice(i,1);paint()}},'Remove'):null)}),
   h('button.line',{onclick(){l.push({name:'',unclear:'.. .. .. . .. .',over:'(over talk)'});paint();$$('.type',d).at(-1).querySelector('input').focus()}},'Add a file type'),
   h('.end',h('button.bare',{onclick:()=>d.close()},'Cancel'),h('button.main',{disabled:!names(),async onclick(){const put=x=>({name:x.name.trim(),unclear:x.unclear.replace(/\s+/g,' ').trim()||INAUDIBLE,over:x.over.replace(/\s+/g,' ').trim()||'(over talk)'});const re=n=>{const x=l.find(x=>x.was==n);return x?x.name.trim():n};s.houses=l.map(put);s.house=re(s.house);if(D&&D.house){D.house=re(D.house);save()}d.close();try{await api('settings',s)}catch(e){fail(e)}if(D)draw(true)}},'Save')))};paint()}
const penButton=()=>h('button',{onclick(){closeMenu();pen.box()}},'¶ size and colour…')
async function moreMenu(at){if(D.word)return menu(at,[h('button',{onclick(){closeMenu();whoIs()}},'Who is who…'),formButton(),tidyButton(),h('button',{onclick(){closeMenu();newLine()}},`Add a line here: ${see(INAUDIBLE)}`,h('span.key','Ctrl I')),penButton()])
 S=await api('state');const no=S.deep_blocked,one=D.speakers.length<2,off=!!no||one,why=one?'There is only one speaker.':no
 menu(at,[h('button',{disabled:off,onclick(){closeMenu();deep.start('overlaps')}},'Check where people talk at once'),h('button',{disabled:off,onclick(){closeMenu();deep.start('all')}},'Check the whole recording (slow)'),off&&h('div',{style:'padding:2px 10px 8px;max-width:270px;color:var(--soft);font-size:13.5px'},why),h('hr'),h('button',{onclick(){closeMenu();newLine()}},`Add a line here: ${see(INAUDIBLE)}`,h('span.key','Ctrl I')),tidyButton(),h('button',{onclick(){closeMenu();proofBox({id:D.id,name:D.name})}},'Check a transcript against this…'),formButton(),penButton(),h('button',{onclick(){closeMenu();redo_all()}},'Transcribe again…')])}
async function redo_all(){const of=D.id,l=D.language;if(!await confirmBox('Transcribe this again?','The words and speakers are worked out from the start. Your edits, speaker names and checks on this transcript are replaced. Export a copy first if you want to keep it.','Transcribe again'))return;await save.now();people=0;lang=l;begin(null,true,of)}
// The transcript as it is printed: two spaces after a sentence, three sentences to a paragraph.
function onPaper(times){const out=[];let last=-1,n=0,line='';const put=()=>{if(line)out.push(line.trimEnd());line=''};const rows=D.rows.filter(r=>counts(r)&&!bare(r));rows.forEach((r,i)=>{if(r.spk!=last||n>=MOST||r.br){put();n=0;line=(times?`[${clock(r.s)}] `:'')+(r.spk!=last?nameOf(r.spk)+': ':'');last=r.spk}
  const w=r.text.split(' ');w.forEach((t,j)=>{if(n>=MOST){put();n=0}const end=full(t,w[j+1]??(rows[i+1]?.spk==r.spk?rows[i+1].text.split(' ')[0]:undefined));line+=see(t)+(end?'  ':' ');if(end)n++})});put();return out.join('\n\n')}
function exportMenu(at){const out=async kind=>{const times=$('.menu input').checked;closeMenu();try{const r=await api('export',{doc:D,kind,times});if(r.saved){toast('Saved '+r.saved+(kind=='docx'?'. Ctrl+S now updates it.':''),'Show file',()=>api('reveal'));await keptNow()}}catch(e){fail(e,'The transcript could not be exported')}}
 menu(at,[h('button',{onclick:()=>out('docx')},kept?'A new Word document':'Word document'),h('button',{onclick:()=>out('txt')},'Plain text'),h('button',{onclick:()=>out('srt')},'Subtitles for a video'),h('hr'),formButton(),h('button',{async onclick(){const times=$('.menu input').checked;closeMenu();await navigator.clipboard.writeText(onPaper(times));toast('Copied')}},'Copy all text'),h('hr'),h('label',h('input',{type:'checkbox',checked:exportMenu.t!==false,onchange(){exportMenu.t=this.checked}}),'Include times')])}

/* ---------- Listening ---------- */
const now=()=>audio.currentTime*1000
function seek(ms){stopAt=null;if(audio.src)audio.currentTime=Math.min(D.ms,Math.max(0,ms))/1000;tickUI()}
let wanted=null
function playFrom(ms){if(!audio.src){wanted=[ms];return}seek(ms);audio.play()}
function toggle(){if(!audio.src)return;stopAt=null;audio.paused?audio.play():audio.pause()}
const skip=s=>seek(now()+s*1000)
audio.onplay=audio.onpause=()=>{const b=$('.play');if(b){b.replaceChildren(ico(audio.paused?'play':'pause'));b.setAttribute('aria-label',audio.paused?'Play':'Pause')}film.sync(true);if(!audio.paused)loop()}
audio.onseeked=()=>tickUI()
function loop(){if(audio.paused||!D)return;if(stopAt&&now()>=stopAt){stopAt=null;audio.pause()}reach(now());tickUI(true);requestAnimationFrame(loop)}
function tickUI(follow){if(!D||!$('.clock'))return;film.sync();const t=now();if(!$('.clock.wait'))$('.clock').textContent=`${clock(t)} / ${clock(D.ms)}`;$('.ribbon').setAttribute('aria-valuenow',Math.round(t/1000));$('.ribbon').setAttribute('aria-valuetext',clock(t));V.draw()
 let i=-1;for(let a=0,b=D.rows.length-1;a<=b;){const m=a+b>>1;if(D.rows[m].s<=t){i=m;a=m+1}else b=m-1}
 const r=D.rows[i],w=r&&t<=r.e+250?r.words.findLastIndex(w=>w.s<=t+40):-1,far=from();if(far!=ahead.at){ahead.at=far;ahead()}if(i==cur&&w==curW)return
 $('.now',root)?.classList.remove('now');const e=r&&els.get(r.id),x=e&&$('.text',e);if(!e?.classList.contains('on')){$('.row.on')?.classList.remove('on');e?.classList.add('on')}if(w>=0&&!x.dirty)(marks.on?x.querySelectorAll(':scope>span:not(.sp)'):x.children)[w]?.classList.add('now')
 if(i!=cur&&follow&&e&&!$('.text:focus')&&(!focusRow||live)&&!$('dialog')&&!(live&&$('.why:hover'))){const b=e.getBoundingClientRect(),s=$('.sheet').getBoundingClientRect();if(b.top<s.top+50||b.bottom>s.bottom-90)$('.sheet').scrollTo({top:$('.sheet').scrollTop+b.top-s.top-s.height*.3,behavior:'smooth'})}
 cur=i;curW=w}
function boost(){boost.on=!boost.on;$('.boost').setAttribute('aria-pressed',String(boost.on));if(!boost.ctx){const c=boost.ctx=new AudioContext,s=c.createMediaElementSource(audio),k=c.createDynamicsCompressor(),g=c.createGain();k.threshold.value=-46;k.ratio.value=9;k.knee.value=14;k.attack.value=.004;k.release.value=.22;g.gain.value=3.2;boost.s=s;boost.k=k;k.connect(g).connect(c.destination)}
 boost.s.disconnect();boost.s.connect(boost.on?boost.k:boost.ctx.destination);boost.ctx.resume()}
// Each speaker has a lane. The shape is the real loudness; yellow ticks are lines still to check.
function ribbon(){const el=$('.ribbon'),cv=$('canvas',el),tip=$('.tip',el);let base=null,key=''
 V.draw=()=>{if(!D||!el.isConnected)return;const W=el.clientWidth,H=el.clientHeight,dpr=devicePixelRatio||1;if(!W)return
  const k=[W,H,dpr,document.documentElement.dataset.theme,!!peaks,D.rows.map(r=>r.spk+tintOf(r)+r.s).join()].join('|')
  if(k!=key){key=k;base=document.createElement('canvas');base.width=W*dpr;base.height=H*dpr;const g=base.getContext('2d');g.scale(dpr,dpr);const css=getComputedStyle(document.documentElement),v=n=>css.getPropertyValue(n).trim()
   const n=Math.max(1,D.speakers.length),top=9,lh=(H-top)/n,step=3;g.fillStyle=v('--line');for(let i=0;i<n;i++)g.fillRect(0,top+lh*(i+.5)-.5,W,1)
   for(const r of D.rows){g.fillStyle=v('--s'+r.spk%8);const a=r.s/D.ms*W,b=Math.max(a+2,r.e/D.ms*W);for(let x=Math.floor(a/step)*step;x<b;x+=step){if(x+step<a)continue;const p=peaks?peaks[Math.min(peaks.length-1,Math.floor(x/W*peaks.length))]:.4,q=Math.max(2,Math.min(lh-2,30)*(.18+.82*p));g.fillRect(x,top+lh*(r.spk+.5)-q/2,step-1,q)}}
   for(const r of D.rows){const k=tintOf(r);if(k){g.fillStyle=v('--'+k.slice(1));g.fillRect(r.s/D.ms*W-1,0,4,6)}}base.head=v('--head')}
  if(cv.width!=base.width||cv.height!=base.height){cv.width=base.width;cv.height=base.height}const g=cv.getContext('2d');g.clearRect(0,0,cv.width,cv.height);g.drawImage(base,0,0);g.fillStyle=base.head;g.fillRect(Math.round(now()/D.ms*W*dpr)-dpr,0,2*dpr,cv.height)}
 const ms=e=>{const b=el.getBoundingClientRect();return Math.max(0,Math.min(1,(e.clientX-b.left)/b.width))*D.ms}
 el.onpointerdown=e=>{el.setPointerCapture(e.pointerId);focusRow=view=null;late=[];seek(ms(e));const r=D.rows[cur];r&&els.get(r.id)?.scrollIntoView({block:'center'})}
 el.onpointermove=e=>{const t=ms(e);tip.hidden=false;tip.style.left=t/D.ms*100+'%';const r=D.rows.find(r=>r.s<=t&&r.e>=t);tip.textContent=clock(t)+(r?' '+nameOf(r.spk):'');if(e.buttons)seek(t)}
 el.onpointerleave=()=>tip.hidden=true;el.onkeydown=e=>{if(e.key=='ArrowLeft'||e.key=='ArrowRight'){e.preventDefault();if(!e.altKey)skip(e.key=='ArrowLeft'?-3:3)}}
 new ResizeObserver(()=>V.draw?.()).observe(el)}

/* ---------- Foot pedal ---------- */
// A pedal says only "button 2 is down". Which button does what is set by pressing each one once.
const PEDALS=[['back','Rewind','b3'],['play','Play','play'],['fwd','Forward','f3']]
const pedals=()=>({step:3,hold:true,rest:1,...(S.local?.pedals||{})})
window.pedal=(id,down)=>{if(pedal.box)return pedal.box(id,down);const p=pedals(),k=PEDALS.find(([k])=>p[k]==id)?.[0]
 if(!k){if(down&&!p.play&&!pedal.told){pedal.told=true;toast('That is a foot pedal. Tell Verbatim what it should do.','Set up',pedalBox)}return}
 $$('.p-'+k).forEach(b=>b.classList.toggle('foot',down));if(k!='play')clearInterval(pedal.k)
 if(!D||!audio.src)return
 if(k=='play'){if(p.hold){if(down){stopAt=null;audio.play()}else{audio.pause();if(p.rest)skip(-p.rest)}}else if(down){const was=!audio.paused;toggle();if(was&&p.rest)skip(-p.rest)}}
 else if(down){const go=()=>skip(k=='back'?-p.step:p.step);go();pedal.k=setInterval(go,450)}}
const pedal=window.pedal
// Some pedals act as a small keyboard. Keys that also write or move the cursor cannot be told apart from typing.
const pedalKey=e=>'key:'+(e.ctrlKey?'Ctrl+':'')+(e.altKey?'Alt+':'')+(e.shiftKey?'Shift+':'')+e.code
const plainKey=e=>!e.ctrlKey&&!e.altKey&&(e.key.length==1||/^(Enter|Tab|Escape|Backspace|Delete|Arrow.*|Home|End|PageUp|PageDown|Shift|CapsLock)$/.test(e.key))
addEventListener('keydown',e=>{const id=pedalKey(e);if(/^(Control|Alt|Shift|Meta)$/.test(e.key))return
 if(pedal.box){if(plainKey(e)){if(!e.repeat&&!/^(Enter|Tab|Escape| |Arrow.*)$/.test(e.key))pedal.box(id,true,e.key);return}e.preventDefault();e.stopPropagation();if(!e.repeat){pedal.keys.set(e.code,id);pedal.box(id,true)}return}
 const p=pedals();if(PEDALS.some(([k])=>p[k]==id)){e.preventDefault();e.stopPropagation();if(!e.repeat){pedal.keys.set(e.code,id);pedal(id,true)}}},true)
addEventListener('keyup',e=>{const id=pedal.keys.get(e.code);if(id){pedal.keys.delete(e.code);e.preventDefault();pedal(id,false)}},true)
pedal.keys=new Map
function pedalBox(){audio.pause();const p=pedals(),down=new Set;let want=p.play?null:'back',say=p.play?'Press a pedal to try it.':'',bad=false
 const put=()=>{S.local.pedals=p;return api('pedals',p).catch(fail)},title=k=>PEDALS.find(x=>x[0]==k)[1]
 const d=box('.feet',h('h2','Foot pedal'),h('p','Press each pedal once to say what it does.'),h('.pads'),h('p.say',{role:'status'}),h('.opts'),h('.end',h('button.bare',{onclick(){for(const[k]of PEDALS)delete p[k];put();want='back';say='';bad=false;draw()}},'Start again'),h('button.main',{onclick:()=>d.close()},'Done')))
 const draw=()=>{fill($('.pads',d),PEDALS.map(([k,t,i])=>h('button.pad'+(want==k?'.want':'')+(down.has(k)?'.down':''),{'aria-label':`${t}: ${p[k]?'set':'not set'}. Press to change.`,onclick(){want=k;say='';bad=false;draw()}},ico(i),h('b',t),h('small',down.has(k)?'Pressed':want==k?'Press it now':p[k]?'Ready':'Not set'))))
  const e=$('.say',d);e.textContent=say||(want?`Press the pedal for ${title(want)}.`:'');e.classList.toggle('bad',bad)
  fill($('.opts',d),h('.set',h('div',h('b','Play pedal')),seg([[true,'Plays while held'],[false,'Press to start, press to stop']],p.hold,v=>{p.hold=v;put()},'Play pedal')),
   h('.set',h('div',h('b','Rewind and forward jump'),h('small','Keep the pedal down to go on jumping.')),seg([1,2,3,5,10].map(n=>[n,n+' s']),p.step,v=>{p.step=v;put()},'Jump')),
   h('.set',h('div',h('b','Go back a little after stopping'),h('small','So that you hear the last words again.')),seg([[0,'Off'],[1,'1 s'],[2,'2 s'],[3,'3 s']],p.rest,v=>{p.rest=v;put()},'Go back after stopping')))}
 pedal.box=(id,on,typed)=>{bad=false
  if(typed){if(want){bad=true;say=`That typed “${typed}”. If it was the pedal: it acts like a normal key, so typing would set it off too. Give the pedal another key, such as F9, with the program that came with it.`;draw()}return}
  let k=PEDALS.find(([k])=>p[k]==id)?.[0]
  if(on&&want){const was=want;for(const[x]of PEDALS)if(p[x]==id&&x!=want)delete p[x];p[want]=id;k=want;put();want=PEDALS.map(x=>x[0]).find(x=>!p[x])||null;say=want?`${title(was)} is set. Now press the pedal for ${title(want)}.`:`${title(was)} is set. Press any pedal to try it.`}
  else if(on)say=k?`That is ${title(k)}.`:'That pedal has no job yet. Choose Rewind, Play or Forward above, then press it again.'
  if(k){on?down.add(k):down.delete(k)}draw()}
 const t=setTimeout(()=>{if(want=='back'&&!say){say='Nothing yet? Unplug the pedal, plug it in again, and close other programs that use it, such as Express Scribe.';draw()}},15000)
 d.addEventListener('close',()=>{pedal.box=null;clearTimeout(t);const o=$('.home');if(o&&D==null)home()});draw()}

/* ---------- Two laptops ---------- */
const perSec=b=>`${Math.round(b/1e6)} MB per second`
// While a file goes to the other laptop: how far, how fast, and a way to stop.
async function sent(job){if(!away())return job;let d,on=true;const look=async()=>{if(!on)return;const q=await api('link-sending').catch(()=>null);if(!on)return
  if(q?.on&&q.total>3e7){if(!d){d=box('.small',h('h2',`Sending to ${S.local.server}`),h('p.cut.n'),h('i.meter'),h('p.num.w'),h('.end',h('button.line',{onclick(){this.disabled=true;api('link-stop')}},'Stop')));d.oncancel=e=>e.preventDefault();d.onclick=null}
   $('.n',d).textContent=q.name;$('.meter',d).style.setProperty('--p',q.done/q.total*100+'%');$('.w',d).textContent=`${gb(q.done)} of ${gb(q.total)}${q.speed?`, ${perSec(q.speed)}, ${deep.left((q.total-q.done)/q.speed)}`:''}`}
  else if(d){d.close();d=null}setTimeout(look,300)};setTimeout(look,300)
 try{return await job}finally{on=false;d?.close()}}
async function lanBox(at){let l=await api('link').catch(fail);if(!l)return;let page=at=='use'?'use':l.using?'using':l.sharing||l.share?'share':'pick',found=null,pick=null,hand=false,busy=false
 const d=box('.lan',h('div')),draw=()=>{fill(d,({pick:start,share:shared,use:search,using:inUse})[page]());busyNow.paint()}
 const work=async f=>{if(busy)return;busy=true;draw();try{await f()}catch(e){fail(e)}busy=false;if(d.isConnected)draw()}
 const start=()=>[h('h2','Two laptops'),h('p','One laptop can do the heavy work while the other is used, with its own foot pedal and files. Connect them with a network cable, or use the same Wi-Fi. Everything between them is encrypted.'),
  h('.roles',h('button.role',{disabled:busy,onclick:()=>{page='use';look();draw()}},h('b','I sit at this laptop'),h('span','The other one does the work.')),h('button.role',{disabled:busy,onclick:()=>work(async()=>{l=await api('link-share',{on:true});page='share'})},h('b','This laptop does the work'),h('span',busy?'Waiting for Windows…':'Windows asks once whether to let the other laptop in. Choose Yes.'))),
  h('.end',h('button.main',{onclick:()=>d.close()},'Close'))]
 const shared=()=>[h('h2',`${l.name} does the work`),l.sharing&&l.guests.length?h('.nowbox',{hidden:true,'data-idle':'It starts by itself when the other laptop asks.'}):null,l.sharing?[l.guests.length?h('p.soft','To connect one more laptop:'):null,h('p','On the other laptop, open Verbatim, choose Two laptops, then “I sit at this laptop”. It asks for this code:'),h('p.code.num',{'aria-label':'Code '+(l.code||'')},l.code?l.code.slice(0,3)+' '+l.code.slice(3):'… …'),h('p',`Keep Verbatim open and the lid up here. ${l.addresses?.length?'Address, if it is asked for: '+l.addresses.join(' or '):'No network yet. Plug in the cable.'}`)]:h('p',l.problem||'Sharing is not running.'),
  l.guests.map(g=>h('.set',h('div',h('b',g.name),h('small',g.on?'Connected':'Not connected now')),h('button.line',{onclick:()=>work(async()=>{l=await api('link-forget',{id:g.id})})},'Remove'))),
  h('.end',h('button.line',{disabled:busy,onclick:()=>work(async()=>{l=await api('link-share',{on:false});page='pick'})},'Stop sharing'),l.sharing?null:h('button.line',{disabled:busy,onclick:()=>work(async()=>{l=await api('link-share',{on:true})})},'Try again'),h('button.main',{onclick:()=>d.close()},'Close'))]
 const look=()=>{found=null;api('link-find').then(r=>{found=r;if(r.length==1&&!pick)pick=r[0];if(d.isConnected&&page=='use'){draw();$('.codein',d)?.focus()}}).catch(fail)}
 const pair=()=>{const a=pick?.addr||$('.addr',d)?.value,c=$('.codein',d).value;return work(async()=>{l=await api('link-pair',{addr:a,code:c});d.close();await home();toast(`Connected to ${l.server}`)})}
 const search=()=>[h('h2','Use another laptop'),l.server&&h('.set',h('div',h('b',l.server),h('small','Connected before, no code needed.')),h('button.main',{onclick:()=>work(async()=>{await api('link-use',{on:true});d.close();home()})},'Use it')),
  found==null&&!hand?h('p.soft','Looking on the network…'):!found?.length&&!hand?h('p','None found. On the other laptop, open Verbatim, choose Two laptops, then “This laptop does the work”.'):null,
  !hand&&found?.length?h('.roles',found.map(f=>h('button.role'+(pick?.addr==f.addr?'.on':''),{'aria-pressed':String(pick?.addr==f.addr),onclick(){pick=f;draw();$('.codein',d).focus()}},h('b',f.name),h('span.num',f.addr)))):null,
  pick||hand?h('form.codes',{onsubmit(e){e.preventDefault();pair()}},hand?h('label','Its address',h('input.addr',{type:'text',placeholder:'192.168.1.20'})):null,h('label','The code it shows',h('input.codein.num',{type:'text',inputmode:'numeric',autocomplete:'off',maxlength:'7',placeholder:'000 000'})),h('button.main',{disabled:busy},busy?'Connecting…':'Connect')):null,
  h('.end',h('button.bare',{onclick(){hand=!hand;pick=null;draw()}},hand?'Search instead':'Type its address'),h('button.line',{onclick(){pick=null;hand=false;look();draw()}},'Search again'),h('button.bare',{onclick:()=>d.close()},'Cancel'))]
 const inUse=()=>[h('h2',`${l.server} does the work`),h('p','It is only needed to make new transcripts. Finished ones are kept on this laptop, with their sound, so you can open, change and save them when the other one is off. Your changes are copied back to it when it is on. The foot pedal works here.'),h('.end',h('button.bare',{onclick:()=>work(async()=>{await api('link-forget',{});d.close();home()})},'Forget it'),h('button.line',{onclick:()=>work(async()=>{await api('link-use',{on:false});d.close();home()})},'Work on this laptop instead'),h('button.main',{onclick:()=>d.close()},'Close'))]
 if(page=='use')look();draw()
 const t=setInterval(async()=>{if(!d.isConnected)return clearInterval(t);if(page!='share'||busy)return;const n=await api('link',{code:true}).catch(()=>null);if(n&&page=='share'&&!busy){const k=JSON.stringify(l);l=n;if(JSON.stringify(n)!=k)draw()}},1200)
 if(page=='share'){l=await api('link',{code:true}).catch(()=>l);draw()}
 d.addEventListener('close',()=>{clearInterval(t);if(page=='share'||page=='pick'){if($('.home'))home()}})}

// The sound comes from the other laptop. If it breaks off, take it up again at the same place.
audio.addEventListener('error',()=>{if(!D||!away()||!audio.src)return;const d=D,t=audio.currentTime||audio.at||0,src='/sound/'+D.id;clearTimeout(audio.k);audio.k=setTimeout(()=>{if(D!=d)return;audio.at=t;audio.src=src;audio.currentTime=t},2000)})

addEventListener('keydown',e=>{if(e.key=='Escape'&&closeMenu()){menu.back?.focus?.();return}
 if((e.ctrlKey&&(e.key=='r'||e.key=='p'))||e.key=='F5')return e.preventDefault()
 if(!D||$('dialog'))return;const typing=e.target.closest('input,select,[contenteditable]'),k=e.key.toLowerCase()
 if((e.ctrlKey&&e.code=='Space')||(e.code=='Space'&&!typing&&!e.target.closest('button'))){e.preventDefault();toggle()}
 else if(e.altKey&&!e.ctrlKey&&/^Digit[1-9]$/.test(e.code)){const p=target(),i=e.code[5]-1,b=D.rows.find(r=>bare(r)&&els.get(r.id)?.contains(document.activeElement));if(b&&D.speakers[i]){e.preventDefault();change(()=>setWho(b,i));setCaret($('.text',els.get(b.id)),0)}else if(p){e.preventDefault();if(D.speakers[i])give(p,i,e.shiftKey);else toast(`There is no speaker ${i+1}`)}}
 else if(e.altKey&&(k=='arrowup'||k=='arrowdown')&&number.all){e.preventDefault();look(k=='arrowup'?-1:1)}
 else if(e.altKey&&(k=='arrowleft'||k=='arrowright')){e.preventDefault();skip(k=='arrowleft'?-3:3)}
 else if(e.ctrlKey&&k=='enter'){e.preventDefault();document.activeElement.blur();const r=D.rows.find(r=>r.id==focusRow&&(todo(r).length||typed?.r==r||view?.r==r));if(r)right(r);else{live=null;onward(nextDue())}}
 else if(e.ctrlKey&&e.shiftKey&&e.code=='Digit8'){e.preventDefault();marks.flip()}
 else if(e.ctrlKey&&k=='i'){e.preventDefault();unheard()}
 else if(e.ctrlKey&&k=='f'){e.preventDefault();find()}
 else if(e.ctrlKey&&k=='s'){e.preventDefault();saveAll()}
 else if(e.ctrlKey&&!typing&&(k=='z'||k=='y')){e.preventDefault();k=='z'&&!e.shiftKey?step(undo,redo):step(redo,undo)}})
short.load()
api('link').then(l=>{S.local=l;return api('job')}).then(j=>j.state=='running'&&(!j.by||away())?working():home()).catch(e=>{if(e.lost)return home();throw e}).catch(e=>{root.textContent=e.message})
