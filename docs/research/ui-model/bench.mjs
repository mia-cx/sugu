// Under CPU throttling: rebuild and diff a view into the DOM, then start a wasm text stack.
// Run bench.sh; needs Chromium and Node 22 or newer.
import {spawn} from 'child_process';import fs from 'fs';import http from 'http';
const dir=fs.mkdtempSync('/tmp/ui-bench-');
const [wasmPath,font]=process.argv.slice(2); // built text-stack .wasm, any .ttf
const page=`<!doctype html><meta charset=utf8><style>.row{display:grid;grid-template-columns:6rem 1fr 5rem 2rem;gap:8px}body{width:1366px;font:13px sans-serif}</style><div id=root></div><script>
const h=(tag,key,props,kids=[])=>({tag,key,props,kids});
function view(s){return h('div','root',{},s.rows.map(r=>h('div',r.id,{class:'row'},[
 h('span','l',{text:r.name}),h('input','s',{type:'range',min:0,max:100,value:r.v,'aria-label':r.name}),
 h('input','n',{type:'number',value:r.v,'aria-label':r.name+' value'}),h('button','x',{text:'x','aria-label':'Remove '+r.name})])))}
function make(v){const e=document.createElement(v.tag);v.el=e;for(const k in v.props)set(e,k,v.props[k]);for(const c of v.kids)e.append(make(c));return e}
function set(e,k,x){if(k==='text')e.textContent=x;else if(k==='value')e.value=x;else e.setAttribute(k,x)}
function patch(a,b){b.el=a.el;for(const k in b.props)if(a.props[k]!==b.props[k])set(b.el,k,b.props[k]);
 const old=new Map(a.kids.map(c=>[c.key,c]));for(const c of b.kids){const o=old.get(c.key);if(o){patch(o,c);old.delete(c.key)}else b.el.append(make(c))}for(const o of old.values())o.el.remove()}
window.dom=(rows,n)=>{const root=document.getElementById('root');root.textContent='';
 let s={rows:Array.from({length:rows},(_,i)=>({id:i,name:'Layer '+i,v:0}))};const t0=performance.now();let t=view(s);root.append(make(t));root.offsetHeight;const first=performance.now()-t0;
 const a=[];for(let i=1;i<=n;i++){const q=performance.now();s={rows:s.rows.map((r,j)=>j===5?{...r,v:i%100}:r)};const u=view(s);patch(t,u);t=u;root.offsetHeight;a.push(performance.now()-q)}
 a.sort((x,y)=>x-y);return{nodes:rows*5+1,first:+first.toFixed(1),median:+a[n>>1].toFixed(2),p95:+a[Math.floor(n*.95)].toFixed(2)}};
window.wasm=async()=>{const b=await(await fetch('/w')).arrayBuffer(),f=new Uint8Array(await(await fetch('/f')).arrayBuffer());
 const t=performance.now();const m=await WebAssembly.compile(b);const c=performance.now();const x=(await WebAssembly.instantiate(m,{})).exports;
 const s=new TextEncoder().encode('Strength 100');const sp=x.alloc(s.length),fp=x.alloc(f.length);new Uint8Array(x.memory.buffer).set(s,sp);new Uint8Array(x.memory.buffer).set(f,fp);
 const i=performance.now();const g=x.draw(sp,s.length,fp,f.length,200,1366,768);const j=performance.now();const g2=x.draw(sp,s.length,fp,f.length,200,1366,768);const k=performance.now();
 return{compile:+(c-t).toFixed(1),firstDraw:+(j-i).toFixed(1),secondDraw:+(k-j).toFixed(1),glyphs:g}};
</script>`;
const srv=http.createServer((q,r)=>{if(q.url==='/w'){r.setHeader('content-type','application/wasm');r.end(fs.readFileSync(wasmPath))}else if(q.url==='/f')r.end(fs.readFileSync(font));else{r.setHeader('content-type','text/html');r.end(page)}}).listen(0);
const port=srv.address().port;
const ch=spawn('/usr/bin/chromium',['--headless=new','--no-first-run','--remote-debugging-port=0','--user-data-dir='+dir,'about:blank'],{stdio:['ignore','ignore','pipe']});
const ws=await new Promise((ok,no)=>{let s='';ch.stderr.on('data',d=>{s+=d;const m=s.match(/ws:\/\/\S+/);if(m)ok(m[0])});setTimeout(()=>no(new Error('no devtools '+s)),20000)});
const base='http://'+new URL(ws).host;const ver=await(await fetch(base+'/json/version')).json();
const tab=await(await fetch(base+'/json/new?http://127.0.0.1:'+port,{method:'PUT'})).json();
const sock=new WebSocket(tab.webSocketDebuggerUrl);await new Promise(r=>sock.onopen=r);let id=0;const p=new Map();sock.onmessage=e=>{const m=JSON.parse(e.data);p.get(m.id)?.(m)};
const send=(method,params={})=>new Promise(r=>{p.set(++id,r);sock.send(JSON.stringify({id,method,params}))});
const ev=async e=>{const m=await send('Runtime.evaluate',{expression:e,awaitPromise:true,returnByValue:true});return m.result.exceptionDetails?JSON.stringify(m.result.exceptionDetails).slice(0,300):m.result.result.value};
await new Promise(r=>setTimeout(r,800));console.log(ver.Browser,'load',fs.readFileSync('/proc/loadavg','utf8').trim());
for(const rate of [1,6]){await send('Emulation.setCPUThrottlingRate',{rate});
 for(const rows of [60,200,500])console.log('throttle',rate,'dom',JSON.stringify(await ev(`dom(${rows},120)`)));
 console.log('throttle',rate,'wasm',JSON.stringify(await ev('wasm()')))}
sock.close();srv.close();ch.kill();ch.on('exit',()=>{fs.rmSync(dir,{recursive:true,force:true,maxRetries:5});process.exit(0)});
