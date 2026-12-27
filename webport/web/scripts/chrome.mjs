import {spawn} from 'node:child_process'; import fs from 'node:fs';
// node chrome.mjs GAMEDIR OUTDIR [URL]: GAMEDIR is only used if the server has no game files. Plays the built page in a separate headless Chrome, from the intro into a race.
// Prints the state of the sound and the number of pictures; saves screenshots in OUTDIR.
const [dir,S,url='http://localhost:4173/']=process.argv.slice(2); fs.mkdirSync(S+'/shots',{recursive:true});
const c=spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless=new','--remote-debugging-port=9377','--user-data-dir='+S+'/chrome','--no-first-run','--mute-audio','--window-size=1100,900','--autoplay-policy=user-gesture-required','about:blank'],{stdio:'ignore'});
const sleep=ms=>new Promise(r=>setTimeout(r,ms)); let t; for(let i=0;i<40;i++){try{t=(await (await fetch('http://127.0.0.1:9377/json')).json()).find(x=>x.type=='page');if(t)break}catch{} await sleep(250)}
const ws=new WebSocket(t.webSocketDebuggerUrl); await new Promise(r=>ws.onopen=r); let id=0; const w={};
ws.onmessage=e=>{const m=JSON.parse(e.data); if(m.id){w[m.id](m)} else if(m.method=='Runtime.exceptionThrown')console.log('EXC',JSON.stringify(m.params).slice(0,400)); else if(m.method=='Log.entryAdded'||m.method=='Runtime.consoleAPICalled')console.log('LOG',JSON.stringify(m.params).slice(0,300))};
const cmd=(method,params={})=>new Promise(r=>{w[++id]=r;ws.send(JSON.stringify({id,method,params}))});
const js=async x=>{const r=await cmd('Runtime.evaluate',{expression:x,awaitPromise:true,returnByValue:true});return r.result.result?.value??r.result.exceptionDetails};
const shot=async n=>{const r=await cmd('Page.captureScreenshot',{format:'png'});fs.writeFileSync(`${S}/shots/chrome_${n}.png`,Buffer.from(r.result.data,'base64'))};
const K={Enter:13,Escape:27,ArrowUp:38,ArrowDown:40,ArrowLeft:37,ArrowRight:39,q:81,o:79};
const key=async(k,ms=120)=>{const p={key:k,code:k.length==1?'Key'+k.toUpperCase():k,windowsVirtualKeyCode:K[k]};await cmd('Input.dispatchKeyEvent',{type:'keyDown',...p});await sleep(ms);await cmd('Input.dispatchKeyEvent',{type:'keyUp',...p});await sleep(150)};
try{ for(const d of ['Page','Runtime','Log','DOM'])await cmd(d+'.enable');
await cmd('Page.addScriptToEvaluateOnNewDocument',{source:`window.__ctx=[];window.__peak=0;const A=window.AudioContext;window.AudioContext=class extends A{constructor(...a){super(...a);__ctx.push(this)}};const cn=AudioNode.prototype.connect;AudioNode.prototype.connect=function(d,...r){if(d instanceof AudioDestinationNode){const a=this.context.createAnalyser();a.fftSize=32768;cn.call(this,a);const b=new Float32Array(32768);setInterval(()=>{a.getFloatTimeDomainData(b);for(const v of b)if(Math.abs(v)>__peak)__peak=Math.abs(v)},300)}return cn.call(this,d,...r)};window.__f=0;const q=requestAnimationFrame.bind(window);(function n(){__f++;q(n)})()`});
await cmd('Page.navigate',{url}); await sleep(2500);
const state=()=>js(`document.getElementById('app').dataset.state`);
if(await state()=='setup'){const root=(await cmd('DOM.getDocument')).result.root.nodeId; const n=(await cmd('DOM.querySelector',{nodeId:root,selector:'#folder'})).result.nodeId;
console.log(JSON.stringify((await cmd('DOM.setFileInputFiles',{nodeId:n,files:[dir]})).error??'files ok')); await sleep(4000);}
console.log(await state());
const box=JSON.parse(await js(`JSON.stringify(document.querySelector('#card .primary').getBoundingClientRect())`)); const p={x:box.x+box.width/2,y:box.y+box.height/2,button:'left',clickCount:1};
await cmd('Input.dispatchMouseEvent',{type:'mousePressed',...p});await cmd('Input.dispatchMouseEvent',{type:'mouseReleased',...p});
const st=async n=>{await shot(n);console.log(n,await js(`JSON.stringify({ctx:__ctx.map(c=>c.state+' '+c.sampleRate),peak:+__peak.toFixed(3),raf:__f,t:Math.round(performance.now())})`),await js('__peak=0'))};
await sleep(4000);await st('a'); await key('Enter');await sleep(1500);await st('b'); // skips the intro
await key('q');await sleep(1500);await st('c');
for(let i=0;i<8;i++){await key('Enter');await sleep(1900);await st('d'+i)}
await cmd('Input.dispatchKeyEvent',{type:'keyDown',key:'q',code:'KeyQ',windowsVirtualKeyCode:81});await sleep(6000);await st('r1');await key('o',300);await sleep(3000);await st('r2');
}finally{ await cmd('Browser.close').catch(()=>{}); c.kill(); process.exit()}
