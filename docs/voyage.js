(()=>{'use strict';
/* The Seeker's Voyage: rules only. No drawing, no clock: step() is one 60 Hz tick. */
const W=1040,H=440,SEA=322,BX=170,DEEP=44;
const LEVELS=[
 {n:'Harbour lights',tip:'Press Space, ↑ or click to leap the reefs.',v:[5,5.8],len:9500,p:['reef','reef','twin','row','reef2'],new:'reef',look:0},
 {n:'Amber shallows',tip:'Press again in the air for a second leap.',v:[5.4,6.3],len:11000,p:['berg','reef','twin','arc','row','reef2'],new:'berg',look:1},
 {n:'Gull straits',tip:'Hold ↓ to dive under the flock.',v:[5.6,6.6],len:12000,p:['flock','flock','reef','flockreef','row','arc'],new:'flock',look:2},
 {n:'Whale road',tip:'Land on a whale and fly. Leap the whirlpools.',v:[5.9,7],len:13500,p:['whale','whale','whirl','reef','flock','berg','whirl'],new:'whale',look:3},
 {n:'Storm front',tip:'Dive under lightning. Leap the live water.',v:[6.3,7.5],len:14500,p:['cloud','spark','cloudspark','reef2','flockreef','arc'],new:'cloud',look:5},
 {n:'The ghost fleet',tip:'They sail toward you. Leap early.',v:[6.6,8],len:15500,p:['ghost','ghost','ghostflock','whirl','berg','mine'],new:'ghost',look:7},
 {n:'The leviathan',tip:'Catch 8 harpoons to drive it off.',v:[7,8],len:1e9,boss:8,p:['spitlow','spithigh','spits','hump','spitlow','spithigh'],new:'spitlow',look:9}];
const TIERS=[['reef','twin','row','reef2'],['berg','arc','flock'],['whale','flockreef'],['whirl','whirlflock'],['cloud','spark'],['hop','bergs'],['ghost','mine'],['fire','fires','cloudspark','ghostflock']];
const rng=s=>()=>(s=(Math.imul(s,1664525)+1013904223)>>>0)/4294967296;
/* Patterns place things in ticks of travel, so spacing stays fair at every speed. */
const arcOrbs=(a,t,h,n,at)=>{for(let i=0;i<n;i++){const k=n>1?i/(n-1)*2-1:0;a('orb',at+k*t,{y:h*(1-.55*k*k)})}};
const PAT={
 reef(a,r){a('reef',0,{w:34+r()*16,h:34+r()*22});arcOrbs(a,11,104,3,0);return 66},
 twin(a,r){a('reef',-4,{w:32,h:36+r()*12});a('reef',5,{w:32,h:40+r()*12});arcOrbs(a,10,112,3,0);return 72},
 reef2(a,r){a('reef',0,{w:36,h:44});a('reef',58,{w:40,h:36+r()*16});arcOrbs(a,8,106,2,0);arcOrbs(a,8,106,2,58);return 124},
 row(a){for(let i=0;i<6;i++)a('orb',i*8,{y:22});return 66},
 arc(a){for(let i=0;i<7;i++)a('orb',i*7,{y:40+Math.sin(i/6*Math.PI)*110});return 78},
 berg(a,r){a('berg',0,{w:58,h:112+r()*16});arcOrbs(a,11,184,3,0);return 92},
 bergs(a){a('berg',0,{w:54,h:112});a('reef',60,{w:36,h:40});arcOrbs(a,10,182,3,0);return 126},
 flock(a){a('flock',0,{w:46});for(let i=0;i<4;i++)a('orb',-9+i*6,{y:-34});return 78},
 flockreef(a,r){a('flock',0,{w:46});a('orb',0,{y:-34});a('reef',52,{w:36,h:38+r()*12});arcOrbs(a,9,106,2,52);return 118},
 whale(a){a('whale',0,{w:128});for(let i=0;i<6;i++)a('orb',12+i*7,{y:128+Math.sin(i/5*Math.PI)*92});a('reef',26,{w:38,h:44});a('reef',34,{w:38,h:52});return 112},
 whirl(a,r){a('whirl',0,{t:13+r()*4});arcOrbs(a,10,112,3,0);return 78},
 whirlflock(a){a('whirl',0,{t:13});arcOrbs(a,8,110,2,0);a('flock',56,{w:46});a('orb',56,{y:-34});return 128},
 cloud(a){a('cloud',0,{t:26});for(let i=0;i<4;i++)a('orb',-9+i*6,{y:-34});return 98},
 spark(a){a('spark',0,{t:28});arcOrbs(a,14,142,4,0);return 98},
 cloudspark(a){a('cloud',0,{t:20});a('orb',0,{y:-34});a('spark',66,{t:22});arcOrbs(a,10,136,3,66);return 148},
 hop(a){a('reef',0,{w:34,h:26});a('roof',0,{w:120,y:98});a('orb',0,{y:58});a('orb',26,{y:20});return 80},
 ghost(a){a('ghost',0,{w:66,h:66});arcOrbs(a,8,126,3,0);return 84},
 ghostflock(a){a('ghost',0,{w:62,h:60});arcOrbs(a,6,122,2,0);a('flock',60,{w:46});a('orb',60,{y:-34});return 128},
 mine(a){a('mine',0,{y:-40});a('mine',12,{y:-40});for(let i=0;i<4;i++)a('orb',-6+i*8,{y:22});return 72},
 fire(a,r){const low=r()<.6;a('fire',0,{y:low?16:-40});if(low)arcOrbs(a,8,118,3,0);else for(let i=0;i<3;i++)a('orb',-8+i*8,{y:22});return 76},
 fires(a){a('fire',0,{y:16});a('fire',50,{y:16});arcOrbs(a,7,116,2,0);arcOrbs(a,7,116,2,50);return 120},
 spitlow(a,r){a('spit',0,{y:14});a('harpoon',0,{y:118});return 78},
 spithigh(a){a('spit',0,{y:62});a('spit',0,{y:120});a('orb',0,{y:-34});return 80},
 spits(a){a('spit',0,{y:14});a('spit',50,{y:62});a('spit',50,{y:120});a('orb',0,{y:112});a('harpoon',50,{y:-34});return 122},
 hump(a){a('hump',-6,{w:52,h:44});a('hump',5,{w:52,h:52});a('harpoon',0,{y:126});return 88}};
class Sim{
 constructor(mode,arg){this.mode=mode;const L=mode==='level'?LEVELS[arg]:null;this.L=L;this.level=arg;
  this.r=rng(mode==='level'?arg*7919+77:arg);this.x=0;this.f=0;this.y=0;this.vy=0;this.air=0;this.jumps=1;this.buf=0;this.pj=0;this.breath=100;this.tired=0;this.bounced=0;
  this.hull=this.max=3;this.safe=0;this.shield=0;this.magnet=0;this.combo=0;this.ct=0;this.bestc=0;this.score=0;this.got=0;this.passed=0;this.harp=0;this.hits=0;this.end=null;this.e=[];this.gx=520;this.last='';this.n=0;this.ev=[];this.total=0;
  if(L&&!L.boss){while(this.gx<L.len-500)this.gen();this.total=this.e.filter(e=>e.k==='orb').length}else this.fill()}
 speed(x=this.x){if(this.L)return this.L.boss?Math.min(8,7+x/60000):this.L.v[0]+(this.L.v[1]-this.L.v[0])*Math.min(1,x/this.L.len);return Math.min(9.6,5.2+x/16000)}
 pool(){if(this.L)return this.L.p;const t=Math.min(TIERS.length,1+Math.floor(this.gx/3600));return TIERS.slice(Math.max(0,t-5),t).flat()}
 gen(){const v=this.speed(this.gx),p=this.pool();let k=this.L&&this.n===0?this.L.new:p[Math.floor(this.r()*p.length)];if(k===this.last&&this.n>1)k=p[Math.floor(this.r()*p.length)];this.last=k;this.n++;
  const lead=26,at=this.gx+lead*v,put=(k,t,o)=>this.e.push({k,x:at+t*v,v,...o,W:o.t?o.t*v:o.w||0,d:0});
  const len=PAT[k](put,this.r);this.gx=at+len*v*(this.L?1:Math.max(.86,1-this.gx/400000));
  if(this.n%9===5){const q=this.r();put('power',len+4-26,{y:70,g:this.hull<this.max&&q<.4?'heart':q<.6?'magnet':'shield'});this.gx+=14*v}}
 fill(){while(this.gx<this.x+W*2.2)this.gen();while(this.e.length&&this.e[0].x<this.x-600)this.e.shift()}
 sx(e){return BX+(e.x-this.x)*(e.k==='ghost'?1.45:e.k==='spit'?1.5:1)}
 fy(e){/* height of a fireball: lands at its own height exactly when it reaches the boat */const d=(e.x-this.x)/e.v;return e.y+Math.abs(Math.sin(d/46*Math.PI))*190}
 bump(n=1){this.combo+=n;this.ct=170;this.bestc=Math.max(this.bestc,this.combo)}
 mult(){return Math.min(5,1+Math.floor(this.combo/6))}
 hurt(e){if(this.safe>0)return;this.combo=0;this.safe=95;e.d=1;if(this.shield){this.shield=0;this.ev.push(['shield']);return}this.hull--;this.hits++;this.ev.push(['hit']);this.vy=-9;this.air=1;this.y=Math.max(this.y,2);this.bounced=1;if(this.hull<=0)this.end='sunk'}
 step(jump,down){if(this.end)return;this.f++;this.ev.length=0;const v=this.speed();this.x+=v;
  if(this.safe)this.safe--;if(this.magnet)this.magnet--;if(this.ct&&!--this.ct)this.combo=0;
  if(jump&&!this.pj)this.buf=8;else if(this.buf)this.buf--;this.pj=jump;
  if(!this.air){
   if(this.buf){this.buf=0;this.vy=this.y<-12?-13.8:-12.4;this.air=1;this.jumps=1;this.bounced=0;this.ev.push(['jump'])}
   else{const want=down&&!this.tired;if(want){this.breath--;if(this.breath<=0)this.tired=1}else{this.breath=Math.min(100,this.breath+2.5);if(!down)this.tired=0}
    const g=want?-DEEP:0;const was=this.y;this.y+=(g-this.y)*.22;if(Math.abs(this.y)<.4)this.y=0;if(was>-6&&this.y<=-6&&want)this.ev.push(['dive'])}}
  else{if(this.buf&&this.jumps>0&&this.y>6){this.buf=0;this.jumps--;this.vy=-11.4;this.bounced=0;this.air=1;this.ev.push(['jump2'])}
   this.air++;this.vy+=.62+(down?1.5:0);if(!jump&&this.vy<-5&&!this.bounced&&this.air>5)this.vy=-5;this.y-=this.vy;
   if(this.y>268){this.y=268;this.vy=Math.max(this.vy,0)}
   if(this.y<=0&&this.vy>0){this.air=0;this.y=down?-8:0;this.vy=0;this.ev.push(['splash'])}}
  const lo=this.y-6,hi=this.y+26;
  for(const e of this.e){const s=e.x-this.x;if(s>W+200)break;if(e.d)continue;const x=this.sx(e)-BX;
   if(e.k==='orb'||e.k==='harpoon'||e.k==='power'){let dy=e.y-(this.y+12);const m=this.magnet?150:0;
    if(Math.abs(x)<46&&Math.abs(dy)<46||m&&x<m&&x>-60&&Math.abs(dy)<m){e.d=1;
     if(e.k==='orb'){this.got++;this.bump();const z=8*this.mult();this.score+=z;this.ev.push(['orb',z,e.y])}
     else if(e.k==='harpoon'){this.harp++;this.bump(2);this.score+=64;this.ev.push(['harpoon',64,e.y]);if(this.harp>=this.L.boss)this.end='won'}
     else{if(e.g==='heart')this.hull=Math.min(this.max,this.hull+1);else if(e.g==='shield')this.shield=1;else this.magnet=600;this.ev.push(['power',e.g,e.y])}}
    else if(x<-60){e.d=2;if(e.k==='orb')this.passed++}
    continue}
   const hw=e.W/2,over=Math.abs(x)<hw+24;
   if(e.k==='whale'){if(over&&this.y<34&&this.y>-14&&(this.vy>0||!this.air)){e.d=3;this.vy=-17;this.air=1;this.y=Math.max(this.y,20);this.jumps=1;this.bounced=1;this.bump(2);this.score+=16;this.ev.push(['whale',16,40])}continue}
   let hit=0,near=99;
   if(e.k==='fire'||e.k==='mine'||e.k==='spit'){const y=e.k==='fire'?this.fy(e):e.y,r=e.k==='spit'?17:15;const cy=Math.max(lo,Math.min(hi,y)),cx=Math.max(-26,Math.min(26,x));hit=Math.hypot(cx-x,cy-y)<r;near=Math.abs(x)<26?Math.abs(cy-y)-r:99}
   else if(over){if(e.k==='flock'){hit=hi>18&&lo<235;near=18-hi}else if(e.k==='cloud'){hit=hi>14;near=14-hi}else if(e.k==='roof'){hit=hi>e.y;near=e.y-hi}
    else if(e.k==='whirl'||e.k==='spark'){hit=this.y<9;near=this.y-9}else{hit=lo<e.h-10;near=lo-e.h+10}}
   if(hit)this.hurt(e);else if(near<16&&near>=0)e.near=1;
   if(x<-hw-40&&!e.d){e.d=2;if(e.near&&!this.safe&&e.k!=='roof'){this.bump();this.score+=4*this.mult();this.ev.push(['near',4*this.mult(),this.y+50])}}}
  if(this.L&&!this.L.boss){if(this.x>=this.L.len&&!this.end)this.end='won'}else this.fill();
  if(this.end==='won')this.ev.push(['won'])}
 stars(){if(this.end!=='won')return[0,0,0];return[1,this.L.boss?this.f<=60*45:this.got>=Math.ceil(this.total*.75),this.hits===0].map(Number)}
 fathoms(){return Math.floor(this.x*.028)}
}
/* Drawing, menus and input. */
function Voyage(cv,store){
let g=cv.getContext('2d');const TAU=Math.PI*2,F='Mukta,"Segoe UI",system-ui,sans-serif',GOLD='#f0c36a',INK='#f3f7f8';
const SKY=[ // top, horizon, sea, crest, light
 ['#0a1730','#3b3a5e','#0e2440','#4f8fd0','#f0c36a'],['#12213f','#a4533f','#13304a','#f0a868','#ffd08a'],['#1a4468','#8fc0cf','#134a63','#bfe6ee','#fff3cf'],['#0b2b3f','#2f8c8c','#0a3a49','#6fd6c8','#d9fff2'],['#241a45','#7a4a86','#1d2350','#b79af0','#f3d9ff'],
 ['#12161f','#3a4658','#141d2b','#8fa6c2','#cfe0f5'],['#27476a','#c5dbe6','#22506e','#ffffff','#ffffff'],['#0a1715','#2c5a4c','#0b2622','#7fd8b0','#c9ffe5'],['#1c0a10','#a83a1e','#2a1118','#ff9a4d','#ffb066'],['#0a0a1c','#5a1f3d','#120f26','#d0637f','#ff8fa3']];
const SAILS=[['Canvas','#b9c4d3',0],['Marigold','#f0b13c',3],['Coral','#ec6f5e',7],['Lagoon','#3fbfb0',11],['Violet','#9a83ee',16],['Moonlight','#ffffff',21]];
let sv={stars:[],best:[],endless:0,sail:0,day:'',daily:0,streak:0,runs:0};try{Object.assign(sv,JSON.parse(store.getItem('dk-voyage-2')||'{}'))}catch(e){}
sv.stars=sv.stars.slice(0,7);sv.best=sv.best.slice(0,7);const old=+(store.getItem('dk-voyage-best')||0);sv.endless=Math.max(sv.endless,old);
const save=()=>{try{store.setItem('dk-voyage-2',JSON.stringify(sv))}catch(e){}};
const total=()=>sv.stars.flat().reduce((a,b)=>a+(b||0),0),open=i=>i===0||(sv.stars[i-1]||[])[0]>0;
const today=()=>{const d=new Date();return d.getFullYear()*10000+(d.getMonth()+1)*100+d.getDate()},prevDay=()=>{const d=new Date(Date.now()-864e5);return d.getFullYear()*10000+(d.getMonth()+1)*100+d.getDate()};
let scr='map',sim=null,mode=['level',0],t=0,acc=0,last=0,parts=[],pops=[],shake=0,stop=0,btn=[],cur=0,jump=false,down=false,intro=0,res=null,keyNav=false,tilt=0;
{let i=0;while(i<6&&(sv.stars[i]||[])[0])i++;cur=i}
const calm=typeof matchMedia==='function'&&matchMedia('(prefers-reduced-motion:reduce)').matches;
const sea=()=>sim?sim.L?sim.L.look:Math.floor(sim.x/6000)%10:LEVELS[cur].look;
const wave=(x,o=sim?sim.x:t*1.5)=>SEA+3.5*Math.sin((x+o)*.018+t*.02)+2*Math.sin((x+o)*.043);
const rr=(x,y,w,h,r,c)=>{g.beginPath();g.roundRect(x,y,w,h,r);g.fillStyle=c;g.fill()},circ=(x,y,r,c)=>{g.beginPath();g.arc(x,y,r,0,TAU);g.fillStyle=c;g.fill()},poly=(p,c)=>{g.beginPath();p.forEach((q,i)=>i?g.lineTo(...q):g.moveTo(...q));g.closePath();g.fillStyle=c;g.fill()};
const txt=(s,x,y,z=16,c=INK,a='left',w=600)=>{g.font=`${w} ${z}px ${F}`;g.textAlign=a;g.textBaseline='middle';g.fillStyle=c;g.fillText(s,x,y)};
const star=(x,y,r,on)=>{const p=[];for(let i=0;i<10;i++){const a=-Math.PI/2+i*Math.PI/5,q=i%2?r*.45:r;p.push([x+Math.cos(a)*q,y+Math.sin(a)*q])}poly(p,on?GOLD:'rgba(255,255,255,.2)')};
const burst=(x,y,n,c,v=4)=>{if(calm)n=Math.ceil(n/3);for(let i=0;i<n;i++){const a=Math.random()*TAU,s=Math.random()*v;parts.push({x,y,vx:Math.cos(a)*s-2,vy:Math.sin(a)*s-v*.5,l:1,c,r:1.5+Math.random()*2.5})}};
const pop=(s,y,c=GOLD)=>pops.push({s,x:BX+20,y:SEA-y,l:1,c});
function begin(m,a){mode=[m,a];sim=new Sim(m,a);scr='play';intro=130;parts=[];pops=[];acc=0;jump=down=false;tilt=0;sv.runs++;save()}
function finish(){const s=sim;res={won:s.end==='won',stars:s.stars(),rec:false,f:s.fathoms()};
 if(s.L){const o=sv.stars[s.level]||[0,0,0];res.fresh=res.stars.map((v,i)=>v&&!o[i]);if(res.won){res.before=total();sv.stars[s.level]=o.map((v,i)=>v|res.stars[i]);res.rec=s.score>(sv.best[s.level]||0);sv.best[s.level]=Math.max(sv.best[s.level]||0,s.score);res.sail=SAILS.findIndex(q=>q[2]>res.before&&q[2]<=total())}}
 else if(s.mode==='endless'){res.rec=res.f>sv.endless;res.old=sv.endless;sv.endless=Math.max(sv.endless,res.f);store.setItem('dk-voyage-best',sv.endless)}
 else{const d=today();if(sv.day!==d){sv.streak=sv.day===prevDay()?sv.streak+1:1;sv.day=d;sv.daily=0}res.rec=res.f>sv.daily;sv.daily=Math.max(sv.daily,res.f)}
 save();scr='end';t0=t}
let t0=0;
function tick(){t++;shake*=.88;for(const p of parts){p.x+=p.vx;p.y+=p.vy;p.vy+=.22;p.l-=.028}parts=parts.filter(p=>p.l>0);for(const p of pops){p.y-=1.1;p.l-=.018}pops=pops.filter(p=>p.l>0);
 if(scr!=='play')return;if(stop>0){stop--;return}if(intro)intro--;sim.step(jump,down);
 const by=SEA-sim.y;if(sim.y<-10&&t%5===0)parts.push({x:BX+Math.random()*30,y:by-10,vx:-2,vy:-1.5,l:.8,c:'rgba(255,255,255,.6)',r:2});
 for(const[k,a,b]of sim.ev){if(k==='orb'){burst(BX+16,SEA-b,7,GOLD,3);pop('+'+a,b+22)}else if(k==='harpoon'){burst(BX+16,SEA-b,22,'#fff',6);pop('Direct hit',b+26,'#fff');shake=9;stop=4}else if(k==='power'){burst(BX,SEA-b,16,'#8ff0d8',5);pop({heart:'Hull patched',shield:'Shield up',magnet:'Magnet'}[a],b+24,'#a8f5e2')}
  else if(k==='whale'){burst(BX,SEA-20,26,'#dff6ff',7);pop('Whale ride',70,'#dff6ff')}else if(k==='near'){pop('Close! +'+a,b,'#ffd9c9')}else if(k==='splash'||k==='dive')burst(BX,SEA,12,SKY[sea()][3],4);else if(k==='jump'||k==='jump2')burst(BX-14,by+4,k==='jump2'?10:6,'rgba(255,255,255,.75)',2.5);
  else if(k==='hit'){burst(BX,by-10,26,'#ff8a70',7);shake=14;stop=7}else if(k==='shield'){burst(BX,by-10,22,'#8ff0d8',7);shake=6}else if(k==='won')for(let i=0;i<5;i++)burst(BX+i*150,160,18,[GOLD,'#ec6f5e','#8ff0d8','#fff'][i%4],7)}
 if(sim.end)finish()}
/* Artwork. Scenery is painted once per sea into sheets at screen resolution, then slid along. */
const hx=h=>(h.length<5?h=h.replace(/[^#]/g,'$&$&'):0,[1,3,5].map(i=>parseInt(h.slice(i,i+2),16))),mixc=(a,b,f)=>{const p=hx(a),q=hx(b);return'#'+p.map((v,i)=>Math.round(v+(q[i]-v)*f).toString(16).padStart(2,'0')).join('')},lit=(h,f)=>f>0?mixc(h,'#ffffff',f):mixc(h,'#040a14',-f),fade=(h,a)=>`rgba(${hx(h)},${a})`;
const lin=(x,y,X,Y,...s)=>{const q=g.createLinearGradient(x,y,X,Y);s.forEach((c,i)=>q.addColorStop(i/(s.length-1),c));return q},rad=(x,y,r,...s)=>{const q=g.createRadialGradient(x,y,0,x,y,r);s.forEach((c,i)=>q.addColorStop(i/(s.length-1),c));return q};
const glow=(x,y,r,c,a=.5)=>{g.fillStyle=rad(x,y,r,fade(c,a),fade(c,a*.35),fade(c,0));g.fillRect(x-r,y-r,2*r,2*r)},path=(d,f,s,w=2)=>{const p=new Path2D(d);if(f){g.fillStyle=f;g.fill(p)}if(s){g.strokeStyle=s;g.lineWidth=w;g.lineCap=g.lineJoin='round';g.stroke(p);g.lineCap='butt'}};
const at=(x,y,f,s=1,r=0)=>{g.save();g.translate(x,y);if(r)g.rotate(r);if(s!==1)g.scale(s,s);f();g.restore()};
const TW=1560,sheets=new Map();
function sheet(key,w,h,paint){const k=cv.width/W,id=key+'@'+cv.width;let c=sheets.get(id);if(!c){if(sheets.size>3)sheets.delete(sheets.keys().next().value);c=document.createElement('canvas');c.width=Math.ceil(w*k);c.height=Math.ceil(h*k);const keep=g;g=c.getContext('2d');g.setTransform(k,0,0,k,0,0);paint();g=keep;sheets.set(id,c)}return c}
/* a mountain line that joins up with itself, shaded facet by facet */
function ridge(r,base,amp,step,top,low,sharp,cap){const n=Math.round(TW/step),h=[];for(let i=0;i<n;i++)h.push(base+amp*(.35+.65*r())*(i%2?1:.42+.3*r()));h.push(h[0]);
 const pts=h.map((v,i)=>[i*step*TW/(n*step),SEA-v]);const line=()=>{g.beginPath();g.moveTo(0,SEA+20);pts.forEach((p,i)=>{if(!i||sharp)return g.lineTo(...p);const q=pts[i-1],m=(p[0]+q[0])/2;g.bezierCurveTo(m,q[1],m,p[1],...p)});g.lineTo(TW,SEA+20);g.closePath()};
 g.fillStyle=lin(0,SEA-base-amp,0,SEA,top,low);line();g.fill();g.save();line();g.clip();
 for(let i=1;i<pts.length-1;i++)if(pts[i][1]<pts[i-1][1]&&pts[i][1]<pts[i+1][1]){const[x,y]=pts[i],R=pts[i+1],L=pts[i-1];
  poly([[x,y-2],[R[0],R[1]],[R[0]+10,SEA+20],[x-step*.12,SEA+20],[x+step*.1,y+(SEA-y)*.45]],fade(lit(low,-.45),.42));poly([[x,y-2],[L[0]+step*.35,L[1]],[x-step*.18,y+(SEA-y)*.6]],fade(lit(top,.35),.2));
  if(cap)poly([[x-step,y-6],[x+step,y-6],[x+step*.5,y+amp*.2],[x+step*.3,y+amp*.13],[x+step*.12,y+amp*.3],[x-step*.06,y+amp*.15],[x-step*.24,y+amp*.28],[x-step*.5,y+amp*.17]],cap)}g.restore();return pts}
const wrap=f=>{for(const o of[-TW,0,TW]){g.save();g.translate(o,0);f();g.restore()}};
const palm=(x,y,s)=>at(x,y,()=>{path('M0 0C4-22 2-44 12-64',0,'#2a1a1c',6);path('M1 0C5-22 3-44 13-64',0,'#6d3c2c',2.5);for(const[a,b]of[[-44,-52],[-34,-84],[8,-96],[52,-84],[58,-50],[34,-34]])path(`M12-64Q${(a+12)/2} ${b-14} ${a} ${b+16}Q${(a+12)/2+3} ${b+2} 12-64`,'#1c2f2b','#3d6a4d',1)},s);
const house=(x,w,h,c,r)=>{rr(x,SEA-h,w,h+14,1,lin(x,0,x+w,0,lit(c,.12),lit(c,-.35)));if(r()<.35)path(`M${x} ${SEA-h}q${w/2}-${w*.95} ${w} 0z`,lit(c,.05));else poly([[x-3,SEA-h],[x+w/2,SEA-h-w*.45],[x+w+3,SEA-h]],lit(c,-.25));for(let y=SEA-h+8;y<SEA-6;y+=13)for(let q=x+5;q<x+w-6;q+=10)if(r()<.62){rr(q,y,4.500,7,1,r()<.7?'#ffd98a':'#f2a65a')}};
const COMP=[
 {far(r,c){ridge(r,24,64,120,mixc(c[1],c[0],.3),mixc(c[1],c[2],.35))},near(r){for(let x=40;x<TW-60;){const w=22+r()*26;if(r()<.75)house(x,w,24+r()*48,['#33405f','#3d3a5c','#2b3a58'][Math.floor(r()*3)],r);x+=w+r()*16}for(const x of[330,1030]){rr(x,SEA-118,13,120,2,'#3a4668');path(`M${x-3} ${SEA-118}q9.500-26 19 0z`,'#c99a4d');glow(x+6,SEA-126,26,'#ffd98a',.6)}for(let x=30;x<TW;x+=140){rr(x,SEA-24,4,36,1,'#1a2238');glow(x+2,SEA-28,18,'#ffc66b',.7);circ(x+2,SEA-28,3,'#fff0c4')}}},
 {far(r,c){ridge(r,12,54,180,mixc(c[1],'#5a2a4a',.4),mixc(c[1],c[2],.45))},near(r){for(let i=0;i<5;i++){const x=120+i*310+r()*60;path(`M${x-110} ${SEA+14}Q${x-40} ${SEA-34} ${x+10} ${SEA-28}T${x+130} ${SEA+14}z`,lin(0,SEA-34,0,SEA+10,'#8a4a3a','#2c1d2e'));palm(x-20,SEA-24,.95);palm(x+22,SEA-24,1.2);if(i%2)palm(x+60,SEA-16,.7)}}},
 {far(r,c){ridge(r,34,70,150,mixc(c[1],'#5d8a94',.5),mixc(c[1],c[2],.3))},near(r){for(let i=0;i<4;i++){const x=70+i*390,h=72+r()*46,w=150+r()*60;path(`M${x} ${SEA+14}L${x+14} ${SEA-h*.8}Q${x+w*.3} ${SEA-h-12} ${x+w*.7} ${SEA-h}L${x+w} ${SEA-h*.35}L${x+w+34} ${SEA+14}z`,lin(x,0,x+w,0,'#e9e4d2','#8a9a94'));for(let k=1;k<6;k++)path(`M${x+8} ${SEA-h*.8+k*h*.17}q${w*.4}-6 ${w*.86} ${h*.08}`,0,'rgba(70,90,88,.32)',1.6);path(`M${x+8} ${SEA-h*.77}Q${x+w*.3} ${SEA-h-20} ${x+w*.72} ${SEA-h-4}L${x+w+2} ${SEA-h*.32}Q${x+w*.6} ${SEA-h*.7} ${x+w*.3} ${SEA-h*.8}T${x+8} ${SEA-h*.77}`,lin(0,SEA-h,0,SEA-h*.5,'#8fbf6a','#3f7a55'))}}},
 {far(r,c){ridge(r,50,100,130,'#1f6a72','#12454f',1,'#dff8f2')},near(r,c){ridge(r,8,46,110,'#0f5358','#0a3540')}},
 {far(r,c){ridge(r,20,60,170,mixc(c[1],c[0],.25),mixc(c[1],c[2],.35))},near(r){for(let i=0;i<5;i++){const x=90+i*300+r()*50,h=88+r()*60;if(i%2){path(`M${x} ${SEA+14}L${x+10} ${SEA-h}Q${x+70} ${SEA-h-26} ${x+126} ${SEA-h+8}L${x+144} ${SEA+14}L${x+102} ${SEA+14}Q${x+100} ${SEA-h*.55} ${x+70} ${SEA-h*.6}Q${x+42} ${SEA-h*.55} ${x+42} ${SEA+14}z`,lin(x,0,x+144,0,'#7b5aa0','#2b2350'),'rgba(220,190,255,.3)',1.5)}else{path(`M${x} ${SEA+14}L${x+16} ${SEA-h}L${x+34} ${SEA-h-18}L${x+52} ${SEA-h+6}L${x+76} ${SEA+14}z`,lin(x,0,x+76,0,'#7b5aa0','#2b2350'));poly([[x+34,SEA-h-18],[x+52,SEA-h+6],[x+76,SEA+14],[x+42,SEA+14]],'rgba(16,12,44,.45)')}}}},
 {far(r,c){ridge(r,40,90,110,'#48566a','#28323f',1)},near(r){ridge(r,6,60,86,'#323d4d','#141c28',1)}},
 {far(r,c){ridge(r,60,110,130,'#b8d8ea','#7ba8c4',1,'rgba(255,255,255,.95)')},near(r){ridge(r,14,58,90,'#e8f6fc','#86b6cf',1,'#ffffff')}},
 {far(r,c){ridge(r,20,56,160,'#2a5a4c','#173a34')},near(r){for(let i=0;i<5;i++){const x=100+i*300+r()*70,t=(r()-.5)*.5;at(x,SEA+6,()=>{path('M-64 8Q-50 26 0 26T70 2L56-8Q0 6-58-6z',lin(0,-10,0,24,'#2f6353','#0d2a26'));for(const m of[-26,14]){path(`M${m} 0L${m+4}-92`,0,'#1d4439',5);path(`M${m-24}-62L${m+30}-70`,0,'#1d4439',3);path(`M${m-20}-60Q${m}-40 ${m+4}-22L${m+10}-30L${m+16}-18L${m+26}-68z`,'rgba(150,225,195,.28)')}},1,t)}}},
 {far(r,c){ridge(r,16,50,140,'#7a2a1c','#3a1418',1)},near(r){for(let i=0;i<3;i++){const x=240+i*520+r()*60,h=112+r()*26;path(`M${x-170} ${SEA+14}Q${x-60} ${SEA-h*.5} ${x-26} ${SEA-h}L${x+26} ${SEA-h}Q${x+64} ${SEA-h*.5} ${x+180} ${SEA+14}z`,lin(x-120,0,x+140,0,'#5a2420','#1b0a10'));glow(x,SEA-h-8,78,'#ff7a30',.8);path(`M${x-26} ${SEA-h}q26 12 52 0l-6 10q-20 8-40 0z`,'#ffd36b');path(`M${x-4} ${SEA-h+8}q-16 34 4 62t-14 ${h-62}`,0,'#ff6a2a',7);path(`M${x-4} ${SEA-h+8}q-16 34 4 62t-14 ${h-62}`,0,'#ffd36b',2.6);path(`M${x+12} ${SEA-h+8}q18 28 8 52t26 50`,0,'#ff6a2a',4.5)}}},
 {far(r,c){ridge(r,24,90,96,'#4a1f3c','#1f1230',1)},near(r){for(let i=0;i<11;i++){const x=40+i*142+r()*50,h=50+r()*90,b=(r()-.5)*44;path(`M${x-20} ${SEA+14}Q${x-6} ${SEA-h*.5} ${x+b} ${SEA-h}Q${x+16} ${SEA-h*.4} ${x+24} ${SEA+14}z`,lin(x-20,0,x+24,0,'#6a2c4c','#160c22'))}}}];
function puff(x,y,s,c,d){at(x,y,()=>{for(const[a,b,q]of[[-58,8,24],[-30,-6,34],[6,-16,42],[42,-4,32],[68,9,22],[4,10,36]]){g.fillStyle=lin(a,b-q,a,b+q,mixc(c,d,Math.max(0,(b-q+58)/110)),mixc(c,d,Math.min(1,(b+q+40)/96)));g.beginPath();g.arc(a,b,q,0,TAU);g.fill()}},s)}
const DAY=[0,1,2,0,0,0,2,0,0,0];
function skyArt(i,c){const r=rng(i*31+5);g.fillStyle=lin(0,0,0,SEA+20,lit(c[0],-.2),c[0],mixc(c[0],c[1],.5),c[1],lit(c[1],.22));g.fillRect(0,0,W,SEA+20);
 if(DAY[i]<2)for(let k=0;k<150;k++){const x=r()*W,y=Math.pow(r(),1.4)*230,z=.4+r()*1.1;g.globalAlpha=(.25+r()*.65)*(1-y/300)*(DAY[i]?.5:1);circ(x,y,z,k%5?'#fff':c[4]);if(k%19===0&&!DAY[i]){glow(x,y,9,'#fff',.35);rr(x-5,y-.4,10,.8,0,'#fff');rr(x-.4,y-5,.8,10,0,'#fff')}}g.globalAlpha=1;
 if(i===3||i===7||i===6)for(let k=0;k<3;k++){g.globalAlpha=i===6?.2:.3;for(let x=0;x<W;x+=3){const y=60+k*26+26*Math.sin(x*.007+k*1.7)+9*Math.sin(x*.023+k),h=70+30*Math.sin(x*.011+k*2);g.fillStyle=lin(0,y-h,0,y+10,fade(k%2?'#b79af0':'#7dffcf',0),fade(k%2?'#8fd6ff':'#7dffcf',.55),fade('#7dffcf',0));g.fillRect(x,y-h,3.2,h+12)}g.globalAlpha=1}
 const mx=W-290,my=150,R=36;if(i===5){glow(mx,my,120,c[4],.25)}else{glow(mx,my,230,c[4],.34);glow(mx,my,92,c[4],.6);
  if(DAY[i]){circ(mx,my,R,rad(mx-8,my-10,R*1.3,'#fffdf0','#ffe3a0',i===2||i===6?'#ffd67a':'#ff9a5a'))}else{circ(mx,my,R,rad(mx-12,my-14,R*1.7,'#fffbea',lit(c[4],.35),lit(c[4],-.35)));g.save();g.beginPath();g.arc(mx,my,R,0,TAU);g.clip();for(const[a,b,q]of[[-12,-8,8],[10,4,11],[-6,16,6],[16,-16,5],[-22,10,5],[2,-22,4]]){circ(mx+a,my+b,q,fade(lit(c[4],-.45),.28));circ(mx+a+1.2,my+b+1.4,q*.82,fade(lit(c[4],.4),.3))}g.restore()}
  g.lineWidth=5;g.strokeStyle=lin(mx-50,my-50,mx+50,my+50,'#ffe3a0','#c98f35','#ffe3a0');g.beginPath();g.arc(mx,my,R+8,0,TAU);g.stroke();for(let a=0;a<TAU;a+=TAU/30)path(`M${mx+Math.cos(a)*(R+5.5)} ${my+Math.sin(a)*(R+5.5)}L${mx+Math.cos(a+.13)*(R+10.5)} ${my+Math.sin(a+.13)*(R+10.5)}`,0,'rgba(70,40,8,.6)',1.6)}}
function back(){const i=sea(),c=SKY[i],o=sim?sim.x:t*1.5,k=cv.width/W;g.drawImage(sheet('sky'+i,W,SEA+20,()=>skyArt(i,c)),0,0,W,SEA+20);
 if(DAY[i]<2&&!calm)for(let q=0;q<16;q++){const x=(q*263.3)%W,y=(q*71.9)%170+10;g.globalAlpha=Math.max(0,Math.sin(t*.035+q*2.1))*.6;circ(x,y,1.4,'#fff')}g.globalAlpha=1;
 const slide=(key,y,h,sp,paint,al=1)=>{const s=sheet(key+i,TW,h,()=>{g.translate(0,-y);paint()}),x=-Math.round(((o*sp)%TW)*k)/k;g.globalAlpha=al;g.drawImage(s,x,y,TW,h);if(x+TW<W)g.drawImage(s,x+TW,y,TW,h);g.globalAlpha=1};
 slide('cloud',0,230,.03,()=>{if(i===5){g.fillStyle=lin(0,0,0,62,'#4d596e','#39445a');g.fillRect(0,0,TW,62)}const r=rng(i+90),n=i===5?17:i===2||i===6?8:6;for(let q=0;q<n;q++){const x=60+q*(TW-120)/n+r()*60,y=i===5?24+r()*56:62+r()*110,s=(i===5?1.2:.42)+r()*.5;wrap(()=>puff(x,y,s,i===5?'#6b788e':DAY[i]?lit(c[4],.5):lit(c[1],.35),i===5?'#27303f':i===2||i===6?mixc(c[1],'#ffffff',.35):c[1]))}},i===5?.96:i===2||i===6?.92:.42);
 slide('far',SEA-230,250,.07,()=>{COMP[i].far(rng(i*7+3),c);g.fillStyle=lin(0,SEA-90,0,SEA,fade(lit(c[1],.2),0),fade(lit(c[1],.2),.62));g.fillRect(0,SEA-90,TW,110)});
 slide('near',SEA-230,250,.19,()=>{wrap(()=>0);COMP[i].near(rng(i*13+8),c);g.fillStyle=lin(0,SEA-46,0,SEA+6,fade(c[1],0),fade(mixc(c[1],c[2],.35),.6));g.globalCompositeOperation='source-atop';g.fillRect(0,SEA-60,TW,80);g.globalCompositeOperation='source-over'})}
function water(){const i=sea(),c=SKY[i],o=sim?sim.x:t*1.5,mx=W-290,edge=(d=0,f=1)=>{g.beginPath();g.moveTo(0,H);for(let x=0;x<=W+6;x+=6)g.lineTo(x,wave(x)*1+d+(f-1)*3*Math.sin((x+o*f)*.031+t*.03));g.lineTo(W,H);g.closePath()};
 edge();g.globalAlpha=.84;g.fillStyle=lin(0,SEA-6,0,H,mixc(c[2],c[1],.34),c[2],lit(c[2],-.4),lit(c[2],-.68));g.fill();g.globalAlpha=1;g.save();edge();g.clip();
 for(let q=0;q<16;q++){const y=SEA+4+q*7,w=(15+q*3.4)*(1+.35*Math.sin(t*.07+q*1.9)),z=mx+7*Math.sin(t*.045+q*1.3);g.globalAlpha=(i===5?.12:.5)*(1-q/19);rr(z-w,y,w*2,2.2,1.1,lit(c[4],.25))}
 for(let q=0;q<4;q++){g.globalAlpha=.1+.05*Math.sin(t*.02+q);const x=((q*330-o*.35)%(W+300)+W+300)%(W+300)-150;g.fillStyle=lin(0,SEA,0,H,fade(lit(c[3],.2),.75),fade(c[3],0));poly([[x,SEA],[x+46,SEA],[x-14,H],[x-120,H]],g.fillStyle)}
 for(const[d,sp,a]of[[26,1.25,.28],[60,1.6,.2],[92,2,.15]]){g.globalAlpha=a;g.beginPath();for(let x=0;x<=W;x+=8){const y=SEA+d+4*Math.sin((x+o*sp)*.016+d);x?g.lineTo(x,y):g.moveTo(x,y)}g.lineWidth=2;g.strokeStyle=lit(c[3],.1);g.stroke()}
 for(let q=0;q<30;q++){const x=((q*131-o*.86)%(W+60)+W+60)%(W+60)-40,y=SEA+22+(q*37)%88,w=9+q%4*5,b=[c[3],GOLD,'#46b3a0'][q%3];g.globalAlpha=.4;rr(x,y,w,5,1.5,lin(0,y,0,y+5,lit(b,.35),lit(b,-.35)))}
 g.globalAlpha=1;g.restore();g.beginPath();for(let x=0;x<=W;x+=6)x?g.lineTo(x,wave(x)):g.moveTo(x,wave(x));g.lineWidth=5;g.strokeStyle=fade(c[3],.35);g.stroke();g.lineWidth=2;g.strokeStyle=lit(c[3],.45);g.stroke();
 for(let q=0;q<26;q++){const x=((q*83-o)%(W+40)+W+40)%(W+40)-20,s=Math.sin(q*5+t*.05);if(s>.1){g.globalAlpha=s*.75;rr(x,wave(x)-1.5,9+q%5*3,2.4,1.2,'#fff')}}g.globalAlpha=1;
 if(calm)return;if(i===5){g.strokeStyle='rgba(205,222,245,.34)';g.lineWidth=1.3;g.beginPath();for(let q=0;q<70;q++){const x=((q*97.3-t*9)%(W+90)+W+90)%(W+90),y=(q*61.7+t*17)%(SEA+20);g.moveTo(x,y);g.lineTo(x-7,y+19)}g.stroke()}
 else if(i===6||i===8)for(let q=0;q<44;q++){const u=i===8?-1:1,x=((q*71.3-o*.5-t*(1+q%3*.4)+18*Math.sin(t*.02+q))%(W+20)+W+20)%(W+20),y=(((q*53.9+u*t*(.7+q%4*.3))%SEA)+SEA)%SEA;g.globalAlpha=.5+.4*Math.sin(t*.08+q);circ(x,y,1+q%3*.7,i===8?'#ffb35a':'#fff')}g.globalAlpha=1}
function boat(x,y,sc=1,sail=SAILS[sv.sail][1],dive=0){const s=1-.62*dive,b=5*Math.sin(t*.1),top=-8-64*s;
 if(sim&&!dive&&!sim.air)for(let q=0;q<5;q++){g.globalAlpha=.55-q*.1;const z=x-40-q*17-(t*2%17);rr(z,wave(z)-2,15-q*2,3,1.5,'#fff')}g.globalAlpha=1;
 at(x,y,()=>{path(`M-2-8V${top-12}`,0,'#3c2415',5);path(`M-3-8V${top-12}`,0,'#a56d3c',2);path(`M-34-12L27 ${top-3}`,0,'#5d3820',4);path(`M-2 ${top-10}L-40-11M-2 ${top-10}L44-14`,0,'rgba(245,225,185,.55)',1);
  const S=new Path2D(`M-30-14Q${13+b} ${-36*s} 25 ${top}Q${37+b} ${-38*s} 27-14Q0-9-30-14z`);g.fillStyle=lin(-24,-10,34,-40*s,lit(sail,-.32),sail,lit(sail,.42),lit(sail,-.06));g.fill(S);g.save();g.clip(S);for(let q=0;q<4;q++)path(`M${-14+q*12}-8Q${2+q*11+b} ${-34*s} ${22+q*5} ${top+4+q*9}`,0,'rgba(40,20,10,.2)',1.1);
  g.globalAlpha=.8;g.strokeStyle='rgba(120,70,16,.75)';g.lineWidth=2.4;g.beginPath();g.arc(15,-30*s,7.5*Math.max(.55,s),0,TAU);g.stroke();rr(11.5,-33.500*s,3.200,3.200,0,'#1b69b2');rr(15.500,-33.500*s,3.200,3.200,0,'#2aadce');rr(11.500,-29.500*s,3.200,3.200,0,'#d98605');rr(15.500,-29.500*s,3.200,3.200,0,'#027a58');g.restore();g.lineWidth=1.3;g.strokeStyle=lit(sail,-.55);g.stroke(S);
  path(`M-2 ${top-12}q-9 ${-3+2*Math.sin(t*.22)} -16 1t-15 ${2*Math.sin(t*.22+1)}l2 7q8-3 14-1t15-1z`,'#ec4f4a','#8f2226',.8);
  if(dive<.5){circ(-20,-19,4,'#c98b5e');path('M-25-20q5-8 10 0z','#fff');path('M-26-8q0-9 6-9t6 9z','#2b6f8f');circ(10,-17,3.400,'#a86b43');path('M5.500-18q4.500-7 9 0z',GOLD);path('M5-8q0-8 5-8t5 8z','#8f3b4c')}
  const hull='M-43-11Q-31 11 0 13Q35 12 47-12Q20-6-43-11z';path(hull,lin(0,-12,0,14,'#a9683a','#6b3a20','#2a140c'));g.save();g.clip(new Path2D(hull));for(const q of[-3,2.500,7.500])path(`M-44 ${q-6}Q0 ${q+5} 48 ${q-7}`,0,'rgba(25,10,4,.5)',1);path('M-44-8Q0 1 48-9',0,'rgba(255,214,150,.45)',1.4);for(let q=-26;q<34;q+=15)circ(q,-.5+Math.abs(q)*-.03,2.200,'#ffd98a');g.restore();path('M-44-12Q20-6 48-13',0,lin(-44,0,48,0,'#c98f35','#ffe7a8','#c98f35'),3);
  path('M44-10Q60-17 55-34Q49-26 41-23Q46-17 38-10z',lin(40,-32,58,-10,'#ffe7a8','#d9962f','#8a5716'),'#6b3f0e',.8);circ(50,-25,1.500,'#2a140c');path('M-43-11q-9-6-7-16q4 7 12 8z','#d9962f');
  glow(36,-20,34,'#ffcf70',.6);rr(33,-25,6,9,1.500,'#fff3c9');path('M32-25h8M32-16h8M36-25v-4',0,'#6b3f0e',1.500)},sc,tilt)}
const foam=(x,y,w,a=.85)=>{g.globalAlpha=a;for(let i=0;i<=6;i++)circ(x-w+i*w/3,y+2+1.5*Math.sin(t*.12+i*2),3.500+(i%3),'#fff');g.globalAlpha=1};
const gem=(x,q)=>{glow(x,q,28,'#ffc65a',.6);const z=.62+.38*Math.abs(Math.cos(t*.045+x*.01));at(x,q,()=>{g.scale(z,1);poly([[0,-13],[11,0],[0,13],[-11,0]],'#d98a1c');poly([[0,-13],[11,0],[0,-2]],'#ffd774');poly([[0,-13],[-11,0],[0,-2]],'#fff0bd');poly([[-11,0],[0,13],[0,-2]],'#f0b13c');path('M0-13L11 0L0 13L-11 0z',0,'#fff3cf',1)});const s=Math.sin(t*.06+x*.03);if(s>.75)at(x-4,q-7,()=>{rr(-5,-.6,10,1.2,.6,'#fff');rr(-.6,-5,1.2,10,.6,'#fff')},(s-.7)*3.3)};
const rock=(x,y,hw,h,a,b,d)=>{const P=[[x-hw-7,y+26],[x-hw*.92,y-h*.3],[x-hw*.62,y-h*.74],[x-hw*.3,y-h*.5],[x+hw*.14,y-h],[x+hw*.46,y-h*.62],[x+hw*.72,y-h*.7],[x+hw+7,y+26]];poly(P,lin(x-hw,y-h,x+hw,y,lit(a,.25),a,b));poly([P[4],P[5],[x+hw*.3,y+26],[x-hw*.04,y-h*.4]],fade(d,.62));poly([P[6],P[7],[x+hw*.42,y+26],[x+hw*.56,y-h*.3]],fade(d,.72));poly([P[2],P[3],[x-hw*.36,y+4],[x-hw*.66,y-h*.2]],fade(d,.4));poly([P[4],[x-hw*.04,y-h*.4],[x-hw*.16,y-h*.56]],fade(lit(a,.7),.55));path('M'+P.slice(1,7).map(p=>p.join(' ')).join('L'),0,fade(lit(a,.6),.75),1.4)};
function ent(e){if(e.d===1||e.d===2&&'orb harpoon power'.includes(e.k)&&sim.sx(e)>BX-60)return;const x=sim.sx(e);if(x<-170||x>W+170)return;const y=wave(x),hw=e.W/2,c=SKY[sea()],q=SEA-e.y;
 if(e.k==='orb')gem(x,q+3*Math.sin(t*.08+e.x));
 else if(e.k==='harpoon'){const z=q+4*Math.sin(t*.09+e.x);glow(x,z,40,'#fff',.6);at(x,z,()=>{path('M-26 0H14',0,'#5d3820',6);path('M-26-1H14',0,'#d9a066',2.500);path('M12-9L34 0L12 9L17 0z',lin(12,-9,12,9,'#fff','#9fb6c6'),'#4c6272',1);path('M-26 0q-8-7-14 0t-10 3',0,'#fff3cf',2)},1,-.38)}
 else if(e.k==='power'){const z=q+4*Math.sin(t*.07),k={heart:'#ff7d86',shield:'#74e8cb',magnet:'#ffb35a'}[e.g];glow(x,z,44,k,.55);circ(x,z,20,rad(x-7,z-9,30,fade('#ffffff',.55),fade(k,.32),fade(k,.6)));g.lineWidth=2;g.strokeStyle=lit(k,.5);g.beginPath();g.arc(x,z,20,0,TAU);g.stroke();at(x,z,()=>{if(e.g==='heart')path('M0 10C-16-1-10-12-4-10Q0-9 0-5Q0-9 4-10C10-12 16-1 0 10z',lin(0,-10,0,10,'#ffb3b8','#d93649'),'#fff',1);else if(e.g==='shield')path('M0-11Q6-7 10-7Q10 6 0 12Q-10 6-10-7Q-6-7 0-11z',lin(-10,0,10,0,'#d8fff3','#2f9d84'),'#fff',1.200);else{path('M-8 8V-1A8 8 0 0 1 8-1V8',0,'#e0483e',6);path('M-8 5V9M8 5V9',0,'#fff',6)}});g.globalAlpha=.8;path(`M${x-13} ${z-9}q5-7 12-7`,0,'#fff',2.500);g.globalAlpha=1}
 else if(e.k==='reef'){rock(x,y,hw,e.h,'#ef7a6e','#a83a48','#5c1830');for(const[a,b]of[[-.7,.1],[.05,.16],[.6,.12]])for(let i=-1;i<2;i++)path(`M${x+hw*a} ${y+2}q${i*5}-8 ${i*8}-${15+e.h*b}`,0,i?'#ffb38a':'#ffd0a8',2.400);foam(x,y,hw+8)}
 else if(e.k==='berg'){rock(x,y,hw,e.h,'#e6f7ff','#8cc4de','#3f86ad');g.globalAlpha=.55;poly([[x-hw*.1,y-e.h*.42],[x+hw*.1,y-e.h*.3],[x-hw*.05,y-4],[x-hw*.3,y-e.h*.1]],'#fff');g.globalAlpha=.3;poly([[x-hw-7,y+8],[x+hw+7,y+8],[x+hw*.5,y+56],[x-hw*.4,y+48]],'#bfeaff');g.globalAlpha=1;foam(x,y,hw+8)}
 else if(e.k==='flock'){for(let i=0;i<5;i++){const z=SEA-42-i*42+3*Math.sin(t*.07+i*2),f=Math.sin(t*.24+i*1.3),X=x+(i%2?9:-9);at(X,z,()=>{path(`M2-1Q12 ${-20*f-7} 31 ${-20*f+2}Q16 ${-5*f} 7 4z`,lin(0,-16,0,8,'#dfe8ee','#8ea3b1'),'#5d7280',.7);path('M-15 0Q-9-7 1-5Q14-3 19 3Q8 7-4 6Q-12 5-15 0z',lin(0,-6,0,7,'#ffffff','#b9c9d4'),'#6b8190',.7);path(`M-2-2Q-10 ${-22*f-6}-30 ${-22*f+3}Q-14 ${-4*f+1} 3 4z`,lin(0,-18,0,8,'#ffffff','#cfdbe3'),'#6b8190',.8);path(`M-30 ${-22*f+3}l9-2l-4 5z`,'#33424d');path('M-15-1l-9 3l9 2z','#f5a02c');circ(-11,-1.500,1.400,'#16222b')})}}
 else if(e.k==='whale'){const z=y+(e.d===3?12:0);at(x,z,()=>{path(`M${-hw-10} 14C${-hw-6}-26 ${-hw*.4}-42 6-38C${hw*.6}-34 ${hw*.8}-12 ${hw+12}-12Q${hw+18}-32 ${hw+36}-34Q${hw+30}-18 ${hw+22}-10Q${hw+34}-6 ${hw+44} 4Q${hw+22} 6 ${hw+8} 6Q${hw*.6} 26 ${-hw*.2} 26Q${-hw} 26 ${-hw-10} 14z`,lin(0,-40,0,26,'#8cc8e6','#3f7fae','#1d4568'),'#173a57',1);path(`M${-hw-9} 12Q${-hw*.4} 8 ${hw*.4} 20Q0 28 ${-hw*.4} 25Q${-hw} 25 ${-hw-9} 12z`,'#dff0f7');for(let i=0;i<5;i++)path(`M${-hw-2+i*5} ${14+i*2.200}Q${-hw*.4+i*4} ${13+i*2} ${i*7-6} ${20+i}`,0,'rgba(40,90,120,.4)',1);path(`M${-hw*.1} 10q14 16 30 14q-6-14-14-20z`,'#2d6690');circ(-hw+16,3,4,'#fff');circ(-hw+15.200,3.300,2.600,'#0b1a24');path(`M${-hw-6} 9q12 5 24 1`,0,'#173a57',1.600);g.globalAlpha=.5;path(`M${-hw*.6}-27Q-10-39 24-33`,0,'#fff',3);g.globalAlpha=1;const u=9*Math.sin(t*.15);for(const k of[-1,1])for(let i=0;i<3;i++)path(`M-18-38Q${-18+k*3} ${-68-u-i*5} ${-18+k*(14+i*6)} ${-62-u+i*9}`,0,`rgba(235,250,255,${.85-i*.22})`,4-i);if(e.d!==3)glow(-18,-70-u,20,'#fff',.4)});foam(x,y+4,hw+6)}
 else if(e.k==='whirl'){at(x,SEA+9,()=>{g.scale(1,.33);g.fillStyle=rad(0,0,hw+18,'#01060c',lit(c[2],-.5),fade(c[2],0));g.beginPath();g.arc(0,0,hw+18,0,TAU);g.fill();for(let i=0;i<9;i++){const R=(hw+14)*(1-i*.095),a=t*(.09+i*.018)+i*2.2;g.beginPath();g.arc(0,0,R,a,a+3.7);g.lineWidth=5.500-i*.4;g.strokeStyle=i%3?fade(lit(c[3],.35),.8-i*.05):'rgba(255,255,255,.9)';g.lineCap='round';g.stroke()}g.lineCap='butt'})}
 else if(e.k==='cloud'){glow(x,60,130,'#aebfff',.25+.2*Math.max(0,Math.sin(t*.5)));for(let i=0;i<4;i++)puff(x-hw*.7+i*hw*.47,36+(i%2)*14,.86,i%2?'#8794ad':'#76839b','#222b3a');for(let k=0;k<4;k++){const z=x-hw*.8+k*hw*.53,s=Math.floor(t/4)*3+k;let d=`M${z} 74`;for(let v=98;v<SEA-4;v+=22)d+=`L${(z+Math.sin(v*7+s)*13).toFixed(1)} ${v}`;d+=`L${z} ${SEA}`;g.globalAlpha=.55+.45*Math.sin(t*.5+k*2);path(d,0,'rgba(140,170,255,.4)',11);path(d,0,'#ffe96b',4.500);path(d,0,'#fff',1.800);glow(z,SEA,24,'#fff3a0',.7)}g.globalAlpha=1}
 else if(e.k==='spark'){g.save();g.beginPath();g.ellipse(x,SEA+6,hw+10,17,0,0,TAU);g.fillStyle=rad(x,SEA+6,hw+10,'rgba(255,240,130,.75)','rgba(255,220,80,.35)','rgba(255,220,80,0)');g.fill();g.restore();for(let k=0;k<3;k++){let d='';for(let v=0;v<=e.W;v+=9)d+=(v?'L':'M')+(x-hw+v).toFixed(1)+' '+(SEA-3+k*4+Math.sin(v*9+Math.floor(t/3)*5+k*3)*(12-k*3)).toFixed(1);path(d,0,'rgba(120,170,255,.35)',8);path(d,0,k?'#ffe96b':'#fff',2.400)}for(let i=0;i<4;i++){const z=x-hw+((i*53+t*3)%e.W);circ(z,SEA-10-(t*2+i*17)%26,1.800,'#fffbd0')}}
 else if(e.k==='roof'){for(const[a,w,l]of[[-1,.36,40],[-.62,.34,18],[-.26,.4,0],[.2,.34,24],[.56,.42,8]]){const L=x+hw*a,w2=hw*w*1.25;poly([[L-4,0],[L+w2+4,0],[L+w2*.72,(q-l)*.62],[L+w2*.5,q-l]],lin(L,0,L+w2,0,'#f1fbff','#a5d3e8','#5d9fc0'));poly([[L+w2*.5,q-l],[L+w2*.72,(q-l)*.62],[L+w2+4,0],[L+w2*.62,0]],'rgba(40,105,145,.45)');path(`M${L+w2*.26} 4L${L+w2*.46} ${q-l-12}`,0,'rgba(255,255,255,.85)',1.800)}}
 else if(e.k==='ghost'){const b=y+5*Math.sin(t*.06);glow(x,b-34,120,'#8dffcf',.5);g.globalAlpha=.9;at(x,b,()=>{for(const m of[-16,14]){path(`M${m}-14V${-32-e.h}`,0,'#2d6d58',4);const f=4*Math.sin(t*.07+m);path(`M${m+2} ${-26-e.h}Q${m-30+f} ${-24-e.h*.5} ${m-24}-26l6 4l4-7l6 8l5-6l5 3z`,lin(m-26,0,m+4,0,'#e6fff5','#5fbf9a'));path(`M${m-14} ${-24-e.h*.6}l6 9l-7 3z`,'#1b4a3c')}path(`M${-hw-12}-22Q${-hw+4}-12 ${hw+6}-22L${hw*.76} 12Q0 20 ${-hw*.7} 12z`,lin(0,-22,0,16,'#9ff0cf','#2d7a63','#123c33'),'#d5ffef',1);path(`M${-hw+2}-10Q0-2 ${hw}-11M${-hw+8} 0Q0 7 ${hw-6}-1`,0,'rgba(10,50,42,.55)',1.200);for(let i=-18;i<30;i+=15){glow(i,-6,10,'#e9ffc0',.8);circ(i,-6,2,'#f8ffd8')}circ(-hw-8,-27,5,'#eafff6');circ(-hw-9.500,-28,1.300,'#123c33');circ(-hw-6,-28,1.300,'#123c33')});g.globalAlpha=1;foam(x,y+4,hw+4,.4)}
 else if(e.k==='mine'){glow(x,q,38,'#ff5f7e',.3+.2*Math.sin(t*.12));path(`M${x} ${q+14}V${H}`,0,'rgba(180,150,170,.4)',2);for(let a=0;a<8;a++){const A=a*TAU/8+.2;path(`M${x+Math.cos(A)*13} ${q+Math.sin(A)*13}L${x+Math.cos(A)*22} ${q+Math.sin(A)*22}`,0,'#c9879d',4.500);circ(x+Math.cos(A)*22,q+Math.sin(A)*22,2.600,'#ffd1dc')}circ(x,q,15,rad(x-5,q-6,22,'#b3708a','#5a2a44','#1f0e1c'));circ(x,q,4,'#ff5f7e');circ(x-1,q-1,1.800,'#fff')}
 else if(e.k==='fire'){const z=SEA-sim.fy(e),land=e.y>0,p=.5+.3*Math.sin(t*.3);if(x>BX-20){g.globalAlpha=p;g.lineWidth=3;g.strokeStyle=land?'#ffb05a':'#8ff0d8';g.beginPath();g.ellipse(x,SEA+(land?0:40),26,7,0,0,TAU);g.stroke();g.beginPath();g.ellipse(x,SEA+(land?0:40),13,3.500,0,0,TAU);g.stroke();g.globalAlpha=1}const dn=sim.fy({...e,x:e.x-e.v})<sim.fy(e)?-1:1;glow(x,z,56,'#ff6a2a',.7);for(let i=5;i>0;i--)circ(x+Math.sin(t*.4+i)*2.500,z-dn*i*7,14-i*2,fade(['#fff0b8','#ffd36b','#ff9a4d','#ff6a2a','#d93a1a'][i-1],.75-i*.1));circ(x,z,15,rad(x-3,z-4,19,'#fffbe0','#ffd36b','#ff7a30','#8f2412'));path(`M${x-8} ${z+2}l5 4l4-6l6 5`,0,'rgba(120,20,5,.6)',1.600)}
 else if(e.k==='spit'){glow(x+4,q,52,'#ff4f8a',.6);for(let i=5;i>0;i--)circ(x+i*9,q+Math.sin(t*.3+i)*2.500,15-i*2.200,fade('#ff6f9a',.62-i*.1));circ(x,q,17,rad(x-5,q-6,23,'#fff2f6','#ff8fb0','#d92a63','#6b0f35'));g.globalAlpha=.8;path(`M${x-11} ${q-6}q4-7 11-7`,0,'#fff',2.400);g.globalAlpha=1}
 else if(e.k==='hump'){const D=`M${x-hw-16} ${y+22}C${x-hw*.8} ${y-e.h*1.1} ${x-hw*.3} ${y-e.h} ${x} ${y-e.h}S${x+hw*.8} ${y-e.h*1.1} ${x+hw+16} ${y+22}z`;for(let i=-2;i<3;i++){const X=x+i*13,Y=y-e.h+Math.abs(i)*5;path(`M${X-8} ${Y+6}Q${X-3} ${Y-12} ${X+7} ${Y-17}Q${X+3} ${Y-4} ${X+9} ${Y+7}z`,lin(0,Y-17,0,Y+7,'#ffb0c0','#b83a63'))}path(D,lin(0,y-e.h,0,y+20,'#b0587f','#6a2c52','#2a1230'),'#1d0b20',1);scales(D,x-hw,y-e.h,e.W,e.h+10);foam(x,y,hw+14)}}
function scales(D,x,y,w,h){g.save();g.clip(new Path2D(D));g.strokeStyle='rgba(255,190,215,.24)';g.lineWidth=1.200;g.beginPath();for(let r=0;r*9<h+9;r++)for(let k=-1;k*13<w+26;k++){const X=x+k*13+(r%2?6.500:0),Y=y+r*9;g.moveTo(X-6,Y);g.quadraticCurveTo(X,Y+8,X+6,Y)}g.stroke();g.restore()}
function neck(x,y,B=H){const N=`M${W+60} ${B}C${W+80} ${y+40} ${W+40} ${y-64} ${x+16} ${y-34}L${x+10} ${y+30}C${W-26} ${y+16} ${W-34} ${y+120} ${W-58} ${B}z`;path(N,lin(x,0,W+20,0,'#b0587f','#6a2c52','#2a1230'),'#1d0b20',1.500);scales(N,x-20,y-60,190,B-y+60);for(let i=0;i<5;i++){const a=x+22+i*22,b=y-37+i*i*1.200;path(`M${a-9} ${b+8}Q${a-2} ${b-16} ${a+13} ${b-24}Q${a+6} ${b-6} ${a+13} ${b+10}z`,lin(0,b-24,0,b+8,'#ffc2cf','#b83a63'))}}
function head(x,y,j){at(x,y,()=>{path(`M-60 ${8+j}Q-30 ${20+j} 14 ${28+j}L30 12L-20 6z`,lin(0,8,0,34,'#7a3358','#33142f'),'#1d0b20',1.200);path(`M-56 10L8 16L10 ${22+j}L-52 ${10+j}z`,'#4a0820');for(let i=0;i<6;i++){poly([[-54+i*11,8],[-48+i*11,8],[-51+i*11,18]],'#fffbe8');poly([[-50+i*11,12+j+i*1.600],[-44+i*11,12+j+i*1.600],[-47+i*11,3+j+i*1.600]],'#f3e6c8')}
  const T='M-70 6Q-66-12-44-15Q-24-38 6-40Q36-40 42-14Q44 10 28 20Q-14 12-70 6z';path(T,lin(0,-40,0,18,'#d0759a','#94456e','#4f1f42'),'#1d0b20',1.300);scales(T,-40,-36,80,56);path('M-34-26Q-16-40 0-34L-8-20z','#5a1f3d');glow(-16,-14,28,'#ffe14a',.85);path('M-28-13Q-16-26-4-13Q-16-6-28-13z','#ffe96b','#5a1f0d',1.200);path('M-17-20Q-13-13-17-8Q-20-13-17-20z','#1a0508');circ(-60,-2,2.500,'#2a0a1a');for(const[a,b]of[[2,-38],[20,-37]])path(`M${a} ${b}Q${a+6} ${b-26} ${a+30} ${b-38}Q${a+20} ${b-16} ${a+17} ${b+3}z`,lin(0,b-38,0,b,'#fff0d8','#c98a6a'),'#4a2030',1);path('M30 4Q58-8 66 8Q54 8 50 22Q40 18 28 20z','#ff8fb0','#7a2345',1)});}
function boss(){const k=sim.harp/sim.L.boss,gone=sim.end==='won'?(t-t0)*2:0,x=W-96+10*Math.sin(t*.03)+gone,y=SEA-112+12*Math.sin(t*.045)+gone,j=6+6*Math.max(0,Math.sin(t*.05));glow(x+20,y,210,'#ff4f8a',.24);neck(x,y);head(x,y,j);
 rr(W/2-154,16,308,18,9,'rgba(6,4,14,.7)');if(k<1)rr(W/2-150,20,300*(1-k),10,5,lin(0,20,0,30,'#ff9ab8','#d92a63'));txt('Leviathan',W/2,48,15,INK,'center')}
function light(){const x=BX+(sim.L.len-sim.x);if(x>W+300)return;const a=.5+.5*Math.sin(t*.04);g.save();g.globalAlpha=.3+.2*a;g.fillStyle=lin(x,0,x-420,0,'rgba(255,225,150,.9)','rgba(255,225,150,0)');g.beginPath();g.moveTo(x,SEA-152);g.lineTo(x-420,SEA-222);g.lineTo(x-420,SEA-60);g.fill();g.restore();path(`M${x-74} ${SEA+16}Q${x-40} ${SEA-20} ${x} ${SEA-18}T${x+90} ${SEA+16}z`,lin(0,SEA-20,0,SEA+14,'#7a6a5c','#2c2a30'));
 const B=`M${x-19} ${SEA-14}L${x-11} ${SEA-138}H${x+11}L${x+19} ${SEA-14}z`;path(B,lin(x-18,0,x+18,0,'#ffffff','#e3ecf0','#8fa3b0'));g.save();g.clip(new Path2D(B));for(const y of[-116,-74,-32])rr(x-22,SEA+y,44,21,0,lin(x-18,0,x+18,0,'#f07a6e','#d9483f','#8a2228'));g.restore();rr(x-3.500,SEA-92,7,11,3,'#ffd98a');rr(x-16,SEA-143,32,6,1,'#2b3a4a');rr(x-9,SEA-161,18,19,2,'#fff1c0');path(`M${x-12} ${SEA-161}Q${x} ${SEA-182} ${x+12} ${SEA-161}z`,'#d9483f');glow(x,SEA-152,64,'#ffe08a',.85)}
function button(x,y,w,h,s,f,o={}){const i=btn.length;btn.push({x,y,w,h,f});const on=o.on;rr(x,y,w,h,h/2,on?GOLD:'rgba(8,18,28,.62)');if(!on){g.lineWidth=1.5;g.strokeStyle='rgba(255,255,255,.35)';g.beginPath();g.roundRect(x,y,w,h,h/2);g.stroke()}txt(s,x+w/2,y+h/2+1,o.z||17,on?'#1b1304':INK,'center',on?700:600);return i}
const POS=[[104,246],[243,190],[382,238],[521,176],[660,230],[799,170],[938,214]];
function map(){back();water();g.fillStyle='rgba(5,12,20,.34)';g.fillRect(0,0,W,H);txt("The Seeker's Voyage",34,40,30,GOLD,'left',700);star(W-128,38,13,1);txt(`${total()} of 21`,W-108,39,19,INK,'left',700);
 g.setLineDash([9,7]);g.lineWidth=4;g.strokeStyle='rgba(240,195,106,.65)';g.beginPath();POS.forEach((p,i)=>{if(!i)return g.moveTo(...p);const q=POS[i-1];g.bezierCurveTo((p[0]+q[0])/2,q[1],(p[0]+q[0])/2,p[1],...p)});g.stroke();g.setLineDash([]);
 POS.forEach(([x,y],i)=>{const o=open(i),s=sv.stars[i]||[],c=SKY[LEVELS[i].look];if(i===cur){g.globalAlpha=.3+.15*Math.sin(t*.08);circ(x,y,44,GOLD);g.globalAlpha=1}circ(x,y,32,i===cur?GOLD:'rgba(255,255,255,.55)');circ(x,y,28,o?c[1]:'#26323f');txt(o?i+1:'',x,y+2,24,'#fff','center',700);if(!o){rr(x-9,y-3,18,14,3,'#8496a5');g.lineWidth=3.5;g.strokeStyle='#8496a5';g.beginPath();g.arc(x,y-4,6,Math.PI,0);g.stroke()}
  for(let k=0;k<3;k++)star(x-19+k*19,y+45,8,s[k]);btn.push({x:x-40,y:y-40,w:80,h:100,f:()=>{if(cur===i&&open(i))begin('level',i);else cur=i}})});
 const o=open(cur),L=LEVELS[cur];rr(30,322,470,96,16,'rgba(6,14,22,.8)');txt(L.n,52,349,23,INK,'left',700);txt(o?L.tip:`Finish ${LEVELS[cur-1].n} to open this sea.`,52,376,16,'#c4d3dc');txt(sv.best[cur]?`Best ${sv.best[cur]} bytes`:o?'Not sailed yet':'',52,400,14.500,'#9fb4c0');if(o)button(372,334,112,44,'Set sail',()=>begin('level',cur),{on:1,z:18});
 button(520,322,242,44,`Endless, best ${sv.endless}`,()=>begin('endless',(Math.random()*2**31)|0));button(776,322,234,44,sv.day===today()?`Today's voyage, ${sv.daily}`:"Today's voyage",()=>begin('daily',today()));
 txt('Sail',524,396,16,'#c4d3dc');SAILS.forEach((q,i)=>{const x=580+i*46,ok=total()>=q[2];if(sv.sail===i)circ(x,395,20,GOLD);circ(x,395,16,ok?q[1]:'#2a3746');if(!ok)txt(q[2],x,396,13,'#a9bac6','center');btn.push({x:x-22,y:373,w:44,h:44,f:()=>{if(ok){sv.sail=i;save()}}})});if(sv.streak>1&&(sv.day===today()||sv.day===prevDay()))txt(`${sv.streak} days in a row`,1008,396,16,GOLD,'right')}
function hud(){for(let i=0;i<sim.max;i++){const x=36+i*30;g.globalAlpha=i<sim.hull?1:.25;circ(x-5,30,7,'#ff8a80');circ(x+5,30,7,'#ff8a80');poly([[x-11.500,33],[x+11.500,33],[x,46]],'#ff8a80')}g.globalAlpha=1;if(sim.shield)txt('Shield',130,35,15,'#a8f5e2');if(sim.magnet)txt('Magnet',sim.shield?186:130,35,15,'#ffc2bb');
 txt(`${sim.score} bytes`,W-70,32,20,GOLD,'right',700);const m=sim.mult();if(sim.combo>2){txt(`×${m}`,W-70,60,24+Math.min(8,sim.combo/4),INK,'right',700);rr(W-190,58,70,6,3,'rgba(255,255,255,.2)');rr(W-190,58,70*sim.ct/170,6,3,GOLD)}
 if(sim.L&&!sim.L.boss){const q=Math.min(1,sim.x/sim.L.len);rr(W/2-160,26,320,7,4,'rgba(255,255,255,.22)');rr(W/2-160,26,320*q,7,4,GOLD);circ(W/2-160+320*q,29.500,8,INK);txt(`${sim.got} of ${sim.total}`,W/2,52,14.500,'#d5e2e9','center')}else if(!sim.L)txt(`${sim.fathoms()} fathoms`,W/2,34,24,INK,'center',700);
 if(sim.y<-6||sim.breath<100){rr(BX-32,SEA+66,64,6,3,'rgba(255,255,255,.25)');rr(BX-32,SEA+66,64*Math.max(0,sim.breath)/100,6,3,sim.breath<30?'#ff8a80':'#8ff0d8')}btn.push({x:W-54,y:10,w:44,h:44,f:pause});rr(W-40,22,6,20,2,INK);rr(W-29,22,6,20,2,INK);
 if(intro){g.globalAlpha=Math.min(1,intro/25);txt(sim.L?sim.L.n:sim.mode==='daily'?"Today's voyage":'Endless voyage',W/2,120,36,GOLD,'center',700);txt(sim.L?sim.L.tip:sim.mode==='daily'?'The same sea for everyone today.':'Beyond the seven seas. It only gets faster.',W/2,156,19,INK,'center');g.globalAlpha=1}}
function world(){g.save();if(!calm)g.translate((Math.random()-.5)*shake,(Math.random()-.5)*shake);back();const low='orb power harpoon mine whirl spark fire spit cloud flock roof';for(const e of sim.e)if(!low.includes(e.k))ent(e);if(sim.L&&sim.L.boss)boss();else if(sim.L)light();
 tilt+=((sim.air?Math.max(-.4,Math.min(.4,sim.vy*.03)):sim.y<-4?.08:.03*Math.sin(t*.07))-tilt)*.2;const dv=Math.min(1,Math.max(0,-sim.y/DEEP)),by=SEA-sim.y+(sim.air||sim.y<-4?0:wave(BX)-SEA);const vis=!(sim.safe&&Math.floor(sim.safe/5)%2)&&sim.end!=='sunk';
 if(vis&&dv<.25)boat(BX,by,1,undefined,dv);water();if(vis&&dv>=.25)boat(BX,by,1,undefined,dv);if(sim.shield){g.lineWidth=3;g.strokeStyle='#8ff0d8';g.globalAlpha=.7;g.beginPath();g.arc(BX+4,by-22,54,0,TAU);g.stroke();g.globalAlpha=1}
 for(const e of sim.e)if(low.includes(e.k))ent(e);if(sim.L&&sim.L.look===7){const q=g.createRadialGradient(BX+60,by,150,BX+60,by,760);q.addColorStop(0,'rgba(160,210,190,0)');q.addColorStop(1,'rgba(160,210,190,.6)');g.fillStyle=q;g.fillRect(0,0,W,H)}
 for(const p of parts){g.globalAlpha=Math.max(0,p.l);circ(p.x,p.y,p.r,p.c)}for(const p of pops){g.globalAlpha=Math.min(1,p.l*2);txt(p.s,p.x,p.y,19,p.c,'center',700)}g.globalAlpha=1;g.restore()}
function panel(){const s=sim,x=W/2;g.fillStyle='rgba(4,10,17,.55)';g.fillRect(0,0,W,H);rr(x-265,62,530,300,22,'rgba(12,26,38,.96)');
 if(scr==='pause'){txt('At anchor',x,130,34,GOLD,'center',700);txt('Take your time. The sea will wait.',x,170,18,'#c4d3dc','center')}
 else if(s.L){txt(res.won?s.L.boss?'The sea is yours':'Safe in port':'Sunk',x,102,34,GOLD,'center',700);const need=s.L.boss?'Under 45 seconds':`Gather ${Math.ceil(s.total*.75)} bytes`,lab=[s.L.boss?'Beat the leviathan':'Reach the port',need,'No damage'];
  for(let i=0;i<3;i++){const on=res.won&&res.stars[i],age=Math.min(1,Math.max(0,(t-t0-12-i*14)/14)),z=on?22*(age<1?1+.8*(1-age):1)*Math.min(1,age*3):22;star(x-150+i*150,162,Math.max(1,z),on&&age>0);txt(lab[i],x-150+i*150,200,15,on?INK:'#93a8b5','center')}
  const miss=Math.ceil(s.total*.75)-s.got;let m=`${s.score} bytes saved${res.rec?', your best yet':''}. Longest chain ${s.bestc}.`;if(res.won&&res.sail>0)m=`New sail: ${SAILS[res.sail][0]}. Choose it on the map.`;else if(res.won&&!s.L.boss&&!res.stars[1])m=`So close: ${miss} more for the second star.`;else if(!res.won)m=s.L.boss?`${s.L.boss-s.harp} harpoons short. You had it worried.`:`${Math.floor(100*s.x/s.L.len)}% of the way there.`;txt(m,x,240,18,'#d5e2e9','center')}
 else{txt(res.rec?'A new record':'Voyage over',x,108,34,GOLD,'center',700);txt(`${res.f} fathoms`,x,162,42,INK,'center',700);txt(res.rec?`${s.score} bytes, longest chain ${s.bestc}`:s.mode==='endless'?`${sv.endless-res.f} short of your best`:`Today's best is ${sv.daily}`,x,206,18,'#d5e2e9','center');if(s.mode==='daily')txt(`${sv.streak===1?'First day':sv.streak+' days in a row'}. A new sea opens tomorrow.`,x,238,16,GOLD,'center')}
 const nx=scr==='end'&&s.L&&res.won&&s.level<6,again=()=>begin(mode[0],mode[0]==='endless'?(Math.random()*2**31)|0:mode[1]);
 if(scr==='pause'){button(x-235,284,150,48,'Map',toMap);button(x-75,284,150,48,'Start over',again);button(x+85,284,150,48,'Sail on',()=>{scr='play'},{on:1})}
 else{const b=nx?x:x+80;button(b-235,284,150,48,'Map',toMap);button(b-75,284,150,48,'Sail again',again,{on:!nx});if(nx)button(x+85,284,150,48,'Next sea',()=>{cur=s.level+1;begin('level',cur)},{on:1})}}
function toMap(){if(sim&&sim.L)cur=res&&res.won&&scr==='end'&&sim.level<6?sim.level+1:sim.level;sim=null;scr='map'}
function pause(){if(scr==='play'){scr='pause';jump=down=false}}
function draw(){const r=cv.getBoundingClientRect(),d=Math.min(3,Math.max(2,window.devicePixelRatio||1))*fine,w=Math.round(r.width*d);if(w&&cv.width!==w){cv.width=w;cv.height=Math.round(w*H/W)}const k=cv.width/W;g.setTransform(k,0,0,k,0,0);g.imageSmoothingQuality='high';btn=[];if(scr==='map')map();else{world();if(scr==='play')hud();else panel()}}
let fine=1,slow=0;
function loop(n){if(last){const gap=n-last;if(gap<250){slow+=((gap>24)-slow)*.03;if(slow>.7&&fine>.5){fine=fine>.8?.7:.5;slow=0}}acc+=Math.min(100,n-last);while(acc>=16.6){tick();acc-=1000/60}}last=n;draw();raf=requestAnimationFrame(loop)}
let raf=0;const pt=e=>{const r=cv.getBoundingClientRect();return[(e.clientX-r.left)*W/r.width,(e.clientY-r.top)*H/r.height]},over=(x,y)=>[...btn].reverse().find(b=>x>=b.x&&x<=b.x+b.w&&y>=b.y&&y<=b.y+b.h);
cv.addEventListener('pointerdown',e=>{e.preventDefault();cv.focus({preventScroll:true});const[x,y]=pt(e),b=over(x,y);if(b)return b.f();if(scr==='play'){cv.setPointerCapture(e.pointerId);if(e.button===2||e.pointerType==='touch'&&x<W*.4)down=true;else jump=true}});
for(const n of['pointerup','pointercancel'])cv.addEventListener(n,e=>{if(e.pointerType==='touch'){const[x]=pt(e);if(x<W*.4)down=false;else jump=false}else jump=down=false});
cv.addEventListener('pointermove',e=>{cv.style.cursor=over(...pt(e))?'pointer':'default'});cv.addEventListener('contextmenu',e=>e.preventDefault());
const J=[' ','ArrowUp','w','W'],D=['ArrowDown','s','S'];
cv.addEventListener('keydown',e=>{const k=e.key;if([...J,...D,'ArrowLeft','ArrowRight','Enter','p','P','r','R','m','M'].includes(k)||k==='Escape'&&scr==='play')e.preventDefault();else return;if(k==='Escape')e.stopPropagation();if(e.repeat)return;
 if(scr==='play'){if(J.includes(k))jump=true;else if(D.includes(k))down=true;else if('pP'.includes(k)||k==='Escape')pause();else if('rR'.includes(k))begin(...mode)}
 else if(scr==='map'){if(k==='ArrowRight')cur=Math.min(9,cur+1);else if(k==='ArrowLeft')cur=Math.max(0,cur-1);else if((k===' '||k==='Enter')&&open(cur))begin('level',cur)}
 else{if(t-t0<20&&scr==='end')return;if('mM'.includes(k))toMap();else if('rR'.includes(k))begin(...mode);else if(k===' '||k==='Enter')btn[btn.length-1].f()}});
cv.addEventListener('keyup',e=>{if(J.includes(e.key))jump=false;if(D.includes(e.key))down=false});cv.addEventListener('blur',pause);document.addEventListener('visibilitychange',()=>{if(document.hidden)pause()});
raf=requestAnimationFrame(loop);
return{begin,pause,stop(){cancelAnimationFrame(raf)},get sim(){return sim},set(o){Object.assign(sv,o)},show(s,c){scr=s;cur=c??cur},tick,draw,press(j,d){jump=j;down=d},get scr(){return scr},get fine(){return fine}}}
window.Voyage=Voyage})();
