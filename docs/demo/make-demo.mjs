// Makes the demo vault used for the README screenshots: node make-demo.mjs [out-file]
// Master password: demo-demo-demo-42. Every name, address and password in it is made up.
import fs from 'fs';
const {subtle}=globalThis.crypto; const enc=new TextEncoder();
const now=Date.now(),d=864e5;
let n=0;const mk=(o)=>Object.assign({id:'demo'+(n++),fav:false,notes:'',created:now-120*d,updated:now-3*d,pwAt:now-30*d},o);
const items=[
 mk({type:'login',name:'Example Mail',fav:true,f:{username:'sample.user@example.com',password:'Qm4!vT8#zR2pLx7&',url:'mail.example.com',totp:'JBSWY3DPEHPK3PXP'},notes:'Recovery codes are printed and in the drawer.'}),
 mk({type:'login',name:'Sample Bank',fav:true,f:{username:'sampleuser01',password:'Hw7nRt2Kq9Lm4Vx8',url:'bank.example.com'},
   pwHistory:[{v:'Bt5mPx3Wd8Nq2Lz6',t:now-35*d},{v:'Fy9kQs4Rj7Mw2Hc5',t:now-210*d}]}),
 mk({type:'login',name:'Game Launcher',f:{username:'SamplePlayer',password:'summer2024',url:'launcher.example.com'}}),
 mk({type:'login',name:'Video Streaming',f:{username:'sample.user@example.com',password:'summer2024',url:'stream.example.com'}}),
 mk({type:'login',name:'Old Forum',f:{username:'sample_player',password:'Pine.Otter.Canvas.Ridge4',url:'forum.example.org'},pwAt:now-520*d}),
 mk({type:'login',name:'Server Panel',f:{username:'admin',password:'Granite.Moose.Harbor.Velvet7',url:'panel.example.net'}}),
 mk({type:'wifi',name:'Home Wi-Fi',f:{ssid:'Sample-5G',password:'maple-lantern-orbit-73',security:'WPA3'}}),
 mk({type:'card',name:'Sample Visa',f:{holder:'SAMPLE USER',number:'4111111111111111',expiry:'08/29',cvv:'123'}}),
 mk({type:'note',name:'Alarm code',notes:'Kept on paper, not here.'}),
];
const presets=[{name:'Bank',opts:{phrase:false,len:16,up:true,lo:true,dg:true,sy:false,amb:true,words:5,sep:'-',cap:true,num:true}},
               {name:'Wi-Fi',opts:{phrase:true,len:20,up:true,lo:true,dg:true,sy:true,amb:false,words:4,sep:'-',cap:false,num:true}}];
const salt=crypto.getRandomValues(new Uint8Array(16)),iv=crypto.getRandomValues(new Uint8Array(12));
const k=await subtle.deriveKey({name:'PBKDF2',salt,iterations:600000,hash:'SHA-256'},await subtle.importKey('raw',enc.encode('demo-demo-demo-42'),'PBKDF2',false,['deriveKey']),{name:'AES-GCM',length:256},false,['encrypt']);
const ct=new Uint8Array(await subtle.encrypt({name:'AES-GCM',iv},k,enc.encode(JSON.stringify({v:1,created:now,settings:{autolock:15,clip:30,lockHidden:false,genPresets:presets},items}))));
const out=process.argv[2]||'demo.nxtvault';
fs.writeFileSync(out,JSON.stringify({app:'nxt-vault',v:1,kdf:{name:'PBKDF2-SHA256',iter:600000,salt:Buffer.from(salt).toString('base64')},cipher:'AES-256-GCM',iv:Buffer.from(iv).toString('base64'),ct:Buffer.from(ct).toString('base64'),saved:new Date().toISOString()}));
