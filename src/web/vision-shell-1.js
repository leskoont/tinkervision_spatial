
function calibrateLittle(points) {
  const [x,y]=points[20], [bx,by]=points[19], [rx,ry]=points[16];
  const u=(x-bx)*640, v=(y-by)*480;
  const cross=-v*(rx-x)*640+u*(ry-y)*480;
  const len=Math.hypot(u,v);
  // Fade the correction as the projected fingers overlap or become edge-on.
  if (len<2) return points;
  const lateral=Math.max(-1,Math.min(1,cross/(len*len)));
  const next=points.slice();
  next[20]=[x+(-0.16*u+0.415*v*lateral)/640,y+(-0.16*v-0.415*u*lateral)/480];
  return next;
}
// Display-only adaptive filtering. Raw observations remain authoritative for control.
class LandmarkFilter {
  constructor() { this.tracks = new Map(); }
  reset() { this.tracks.clear(); }
  update(hands, time) {
    const counts = new Map();
    for (const h of hands) counts.set(h.side, (counts.get(h.side) || 0) + 1);
    const active = new Set();
    const result = hands.map(h => {
      const points = Array.isArray(h.landmarks) && h.landmarks.length===21 ? (h.landmark_model==="mediapipe_int8_224" ? h.landmarks : calibrateLittle(h.landmarks)) : h.landmarks; h={...h,landmarks:points};
      if (counts.get(h.side) !== 1 || !Array.isArray(points) || points.length !== 21) {
        this.tracks.delete(h.side); return h;
      }
      active.add(h.side);
      const input = points.flat();
      let state = this.tracks.get(h.side);
      const gap = state ? time - state.time : Infinity;
      const jump = state ? Math.hypot(input[0] - state.raw[0], input[1] - state.raw[1]) : Infinity;
      if (!state || state.model !== h.landmark_model || (h.track_id !== undefined && state.trackId !== h.track_id) || gap <= 0 || gap > 0.25 || jump > 0.18) {
        state = { model: h.landmark_model, trackId: h.track_id, time, raw: input.slice(), value: input.slice(), derivative: input.map(() => 0) };
        this.tracks.set(h.side, state); return h;
      }
      // Estimate in-plane palm motion in image pixels (the frame is 4:3).
      // Transport the previous filtered skeleton before smoothing finger flexion.
      const anchors = [0, 5, 9, 13, 17];
      const center = values => anchors.reduce(([x, y], j) =>
        [x + values[2*j]*640/5, y + values[2*j+1]*480/5], [0, 0]);
      const oldCenter = center(state.value), newCenter = center(input);
      let dot = 0, cross = 0, energy = 0;
      for (const j of anchors) {
        const x = state.value[2*j]*640-oldCenter[0], y = state.value[2*j+1]*480-oldCenter[1];
        const u = input[2*j]*640-newCenter[0], v = input[2*j+1]*480-newCenter[1];
        dot += x*u + y*v; cross += x*v - y*u; energy += x*x + y*y;
      }
      const angle = Math.atan2(cross, dot);
      const dx = newCenter[0]-oldCenter[0], dy = newCenter[1]-oldCenter[1];
      const displacement = Math.hypot(dx, dy, angle*Math.sqrt(energy/5));
      if (energy > 100 && Math.abs(angle) < Math.PI/3) {
        const weight = Math.min(0.9, Math.max(0, (displacement-4)/8));
        const cos = Math.cos(angle*weight), sin = Math.sin(angle*weight);
        for (let j=0; j<21; j++) {
          const x=state.value[2*j]*640-oldCenter[0], y=state.value[2*j+1]*480-oldCenter[1];
          state.value[2*j]=(oldCenter[0]+dx*weight+cos*x-sin*y)/640;
          state.value[2*j+1]=(oldCenter[1]+dy*weight+sin*x+cos*y)/480;
        }
      }
      const alpha = cutoff => 1 / (1 + 1 / (2 * Math.PI * cutoff * gap));
      const da = alpha(1);
      for (let i = 0; i < input.length; i++) {
        const velocity = (input[i] - state.raw[i]) / gap;
        state.derivative[i] += da * (velocity - state.derivative[i]);
        const a = alpha(1.2 + 15 * Math.abs(state.derivative[i]));
        state.value[i] += a * (input[i] - state.value[i]);
      }
      state.raw = input.slice(); state.time = time;
      return { ...h, landmarks: points.map((_, i) => state.value.slice(i * 2, i * 2 + 2)) };
    });
    for (const key of this.tracks.keys()) if (!active.has(key)) this.tracks.delete(key);
    return result;
  }
}

const landmarkFilter=new LandmarkFilter();

const $=id=>document.getElementById(id),img=$('stream'),canvas=$('overlay'),ctx=canvas.getContext('2d');let running=true,showHands=true,localActive=false,controlBusy=false,controlState=null;const owner=Array.from(crypto.getRandomValues(new Uint8Array(16)),v=>v.toString(16).padStart(2,'0')).join('');const edges=[[0,1],[1,2],[2,3],[3,4],[0,5],[5,6],[6,7],[7,8],[5,9],[9,10],[10,11],[11,12],[9,13],[13,14],[14,15],[15,16],[13,17],[0,17],[17,18],[18,19],[19,20]];let viewGeneration=0;function next(){if(running&&!showHands)img.src='/frame.jpg?'+Date.now()}function start(){viewGeneration++;running=true;$('toggle').textContent='Остановить';$('placeholder').textContent='Подключаем камеру…';next()}function stop(){viewGeneration++;landmarkFilter.reset();if(localActive)sendControl('disarm');running=false;img.removeAttribute('src');ctx.clearRect(0,0,640,480);$('toggle').textContent='Запустить';$('placeholder').textContent='Трансляция остановлена';$('placeholder').style.display='block';$('hand-status').textContent='Пауза';$('count').textContent='0';$('latency').textContent='—';$('hands-list').replaceChildren();$('hand-empty').hidden=false;$('hand-empty').textContent='Трансляция остановлена.'}$('toggle').onclick=()=>running?stop():start();$('hands-toggle').onclick=()=>{viewGeneration++;if(showHands&&localActive)sendControl('disarm');showHands=!showHands;$('hands-toggle').textContent=showHands?'Скрыть кисти':'Показать кисти';if(!showHands){next();ctx.clearRect(0,0,640,480);$('hand-status').textContent='Выключено';$('count').textContent='0';$('latency').textContent='—';$('hands-list').replaceChildren();$('hand-empty').hidden=false;$('hand-empty').textContent='Визуализация отключена.'}};img.onload=()=>{if(running){$('placeholder').style.display='none';if(!showHands)setTimeout(next,0)}};img.onerror=()=>{if(running)setTimeout(next,400)};async function updateCamera(){try{let r=await fetch('/api/status',{cache:'no-store'});if(!r.ok)throw Error();let s=await r.json(),live=running&&s.camera==='live';$('status').classList.toggle('off',!live);$('status').textContent=live?'Камера работает':running?(s.camera==='error'?'Камера недоступна':'Подключение'):'Пауза';if(running&&!live){$('placeholder').style.display='block';$('placeholder').textContent=s.camera==='error'?'Камера недоступна. Проверьте USB.':'Подключаем камеру…'}}catch(e){$('status').textContent='Нет связи';$('status').classList.add('off')}}async function sendControl(action,extra={}){try{let r=await fetch('/api/control',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({action,owner,...extra})});let data=await r.json();if(!r.ok)throw Error(data.error||'Ошибка');controlState=data.control;if(action==='arm')localActive=true;if(action==='disarm'||action==='side')localActive=false;renderControl();return true}catch(e){if(action==='heartbeat')localActive=false;$('mouse-status').textContent=action==='arm'?'Не удалось включить. Проверьте клиент Windows.':'Связь с клиентом потеряна.';return false}}
function renderControl(){if(!controlState)return;const c=controlState;const live=running&&showHands&&c.client_connected;const handVisible=latestHands.some(h=>h.side===c.leading);$('leading').value=c.leading;$('leading').disabled=!!c.requested;$('mouse-toggle').disabled=controlBusy||!live||(!c.requested&&!handVisible);$('mouse-toggle').textContent=c.requested?'Выключить управление мышью':'Включить управление мышью';if(!c.requested)localActive=false;const acknowledged=c.client_generation===c.generation;$('mouse-status').textContent=!c.client_connected?'Запустите клиент Windows на этом компьютере.':!running||!showHands?'Включите камеру и отображение кистей.':c.requested?(acknowledged&&c.client_state==='enabled'?'Управление включено. Esc — остановка.':acknowledged&&c.client_state==='dry-run'?'Тестовый режим: курсор не двигается.':'Отправляем команду клиенту…'):c.client_state==='lost'?'Рука потеряна; управление отключено.':!handVisible?'Покажите выбранную руку целиком.':'Управление выключено. Разожмите пальцы перед включением.'}
let latestHands=[];$('mouse-toggle').onclick=async()=>{if(!controlState)return;controlBusy=true;renderControl();await sendControl(controlState.requested?'disarm':'arm');controlBusy=false;renderControl()};$('leading').onchange=()=>sendControl('side',{leading:$('leading').value});setInterval(()=>{if(localActive)sendControl('heartbeat')},900);window.addEventListener('pagehide',()=>{if(localActive)navigator.sendBeacon('/api/control',new Blob([JSON.stringify({action:'disarm',owner})],{type:'application/json'}))});
let lastDrawSequence=null,resultArrivals=[];
let handFrameURL=null;
async function loadHandFrame(result,generation=viewGeneration){
  if(!Number.isFinite(result.captured_at))throw Error('Missing capture time');
  let jpeg;
  if(result.frame_blob instanceof Blob){
    jpeg=result.frame_blob;
  }else if(typeof result.frame_jpeg==='string'){
    const bytes=Uint8Array.from(atob(result.frame_jpeg),c=>c.charCodeAt(0));
    jpeg=new Blob([bytes],{type:'image/jpeg'});
  }else{
    const response=await fetch('/frame.jpg?at='+encodeURIComponent(result.captured_at),
      {cache:'no-store',signal:AbortSignal.timeout(3000)});
    if(!response.ok)throw Error('Captured frame unavailable');
    const stamp=Number(response.headers.get('X-Captured-Monotonic'));
    if(Math.abs(stamp-result.captured_at)>0.000001)throw Error('Frame timestamp mismatch');
    jpeg=await response.blob();
  }
  const url=URL.createObjectURL(jpeg);
  try{
    const decoded=new Image();decoded.src=url;await decoded.decode();
    if(!running||!showHands||generation!==viewGeneration)return;
    img.src=url;await img.decode();
    if(handFrameURL)URL.revokeObjectURL(handFrameURL);
    handFrameURL=url;
  }finally{
    if(handFrameURL!==url)URL.revokeObjectURL(url);
  }
}
let lastWaitingFrame=0;
async function loadWaitingFrame(){
  const generation=viewGeneration;
  const now=performance.now();
  if(now-lastWaitingFrame<100)return;
  lastWaitingFrame=now;
  const response=await fetch('/frame.jpg?waiting='+now,
    {cache:'no-store',signal:AbortSignal.timeout(3000)});
  if(!response.ok)return;
  const captured=Number(response.headers.get('X-Captured-Monotonic'));
  ctx.clearRect(0,0,640,480);
  await loadHandFrame({captured_at:captured,frame_blob:await response.blob()},generation);
}
async function updateHands(){const generation=viewGeneration;if(!showHands||!running){landmarkFilter.reset();latestHands=[];renderControl();return}try{const requestStart=performance.now();let r=await fetch('/api/hands?image=1&after_sequence='+encodeURIComponent(lastDrawSequence??-1),{cache:'no-store',signal:AbortSignal.timeout(3000)});if(!r.ok)throw Error();let s=await r.json();if(!showHands||!running||generation!==viewGeneration)return;const received=performance.now(),rtt=received-requestStart;controlState=s.control;renderControl();$('http-rtt').textContent=Math.round(rtt)+' мс';$('result-age').textContent=s.fresh?Math.round(s.age_ms+rtt)+' мс':'—';if(!s.fresh){landmarkFilter.reset();latestHands=[];resultArrivals=[];$('result-rate').textContent='—';await loadWaitingFrame();if(!running||!showHands||generation!==viewGeneration)return;}if(s.sequence===lastDrawSequence&&s.fresh)return;if(s.fresh){await loadHandFrame(s);if(!running||!showHands||generation!==viewGeneration)return;$('result-age').textContent=Math.round(s.age_ms+performance.now()-requestStart)+' мс';lastDrawSequence=s.sequence;resultArrivals.push(received);resultArrivals=resultArrivals.filter(t=>received-t<1000);$('result-rate').textContent=resultArrivals.length+' /с'}ctx.clearRect(0,0,640,480);window.drawCalibrationBounds?.(ctx);const hands=s.fresh?s.hands:[];latestHands=hands;controlState=s.control;renderControl();$('hand-status').textContent=s.fresh?'Работает':'Запуск модели';$('count').textContent=hands.length;$('latency').textContent=s.fresh?Math.round(s.elapsed_ms)+' мс':'—';$('hand-empty').hidden=hands.length>0;$('hand-empty').textContent=s.fresh?'Покажите руки камере.':'Загружаем модель…';$('hands-list').replaceChildren(...hands.map(h=>{const box=document.createElement('div');box.className='hand';const title=document.createElement('strong');title.textContent=h.side==='left'?'Левая кисть':'Правая кисть';const text=document.createElement('p');text.textContent='Сближение: '+Math.round(h.pinch*100)+'% · X '+h.x.toFixed(2)+' / Y '+h.y.toFixed(2);box.append(title,text);return box}));for(const h of landmarkFilter.update(hands,Number.isFinite(s.captured_at)?s.captured_at:received/1000)){const points=h.landmarks;if(!Array.isArray(points)||points.length!==21)continue;ctx.strokeStyle=h.side==='left'?'#79e9ae':'#7ac8ff';ctx.fillStyle=ctx.strokeStyle;ctx.lineWidth=3;ctx.beginPath();for(const [a,b] of edges){ctx.moveTo(points[a][0]*640,points[a][1]*480);ctx.lineTo(points[b][0]*640,points[b][1]*480)}ctx.stroke();for(const [x,y] of points){ctx.beginPath();ctx.arc(x*640,y*480,4,0,Math.PI*2);ctx.fill()}const a=points[4],b=points[8];ctx.strokeStyle=h.pinch>=0.75?'#ffd46a':'#eef6f1';ctx.lineWidth=2;ctx.setLineDash([5,4]);ctx.beginPath();ctx.moveTo(a[0]*640,a[1]*480);ctx.lineTo(b[0]*640,b[1]*480);ctx.stroke();ctx.setLineDash([]);ctx.beginPath();const palm=[0,5,9,13,17].reduce((s,i)=>[s[0]+points[i][0]/5,s[1]+points[i][1]/5],[0,0]);ctx.arc(palm[0]*640,palm[1]*480,10,0,Math.PI*2);ctx.stroke();ctx.beginPath();ctx.moveTo(palm[0]*640-5,palm[1]*480);ctx.lineTo(palm[0]*640+5,palm[1]*480);ctx.moveTo(palm[0]*640,palm[1]*480-5);ctx.lineTo(palm[0]*640,palm[1]*480+5);ctx.stroke()}}catch(e){if(generation!==viewGeneration)return;latestHands=[];renderControl();landmarkFilter.reset();ctx.clearRect(0,0,640,480);$('hand-status').textContent='Нет связи';$('count').textContent='0';$('latency').textContent='—'}}async function pollHands(){try{await updateHands()}finally{setTimeout(pollHands,10)}}start();updateCamera();pollHands();setInterval(updateCamera,1000);
