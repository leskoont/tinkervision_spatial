// Presentation telemetry only. Existing camera/control transport remains authoritative.
(() => {
 const monitor=document.documentElement.dataset.view==='monitor';
 document.querySelector(monitor?'.nav-monitor':'.nav-playground').setAttribute('aria-current','page');
 document.title=monitor?'Tinker Vision · Live Monitor':'Tinker Vision · Playground';
 if(!monitor)return;
 const dock=document.getElementById('pg-control-dock');
 const camera=dock.querySelector('section.panel'),aside=dock.querySelector('aside');
 const metrics=document.querySelector('.metric-grid');aside.prepend(metrics);
 camera.querySelector('.bar>span').innerHTML='<strong class="view-heading">USB-камера</strong>';
 const full=document.createElement('button');full.type='button';full.textContent='⛶ Развернуть';full.onclick=()=>camera.querySelector('.feed').requestFullscreen().catch(()=>{});camera.querySelector('.actions').prepend(full);
 const bottom=document.createElement('div');bottom.className='camera-bottom';bottom.innerHTML='<span>640 × 480</span><span id="dash-age">Возраст кадра —</span><span id="dash-sequence">Кадр —</span>';camera.append(bottom);
 const graph=document.createElement('section');graph.className='performance';graph.setAttribute('aria-label','История времени обработки');graph.innerHTML='<div class="performance-title"><span>Время обработки</span><small>Последние 60 кадров</small></div><svg viewBox="0 0 900 90" preserveAspectRatio="none" role="img" aria-label="График времени обработки кадров на плате"><defs><linearGradient id="chart-gradient" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#f38a4b" stop-opacity=".16"/><stop offset="100%" stop-color="#f38a4b" stop-opacity="0"/></linearGradient></defs><path class="chart-grid" d="M0 15H900 M0 45H900 M0 75H900"/><path id="dash-chart-fill" class="chart-fill"/><path id="dash-chart" class="chart-line"/></svg><div class="chart-legend"><span>Среднее <b id="dash-mean">—</b></span><span>P95 <b id="dash-p95">—</b></span><span id="dash-chart-scale">Ожидание данных</span></div>';camera.append(graph);
 const settings=aside.querySelector('.cursor-settings');const fold=document.createElement('details');fold.className='settings-fold';const summary=document.createElement('summary');summary.textContent='Настройки курсора и калибровка';settings.before(fold);fold.append(summary,settings);
 aside.querySelector('.control').after(graph);
 aside.querySelector('.bar strong').textContent='Руки';
 const set=(id,text)=>document.getElementById(id).textContent=text;
 const history=[];let lastResult=0;
 window.addEventListener('vision-camera',e=>{const s=e.detail;set('dash-fps',running&&s.camera==='live'&&Number.isFinite(s.fps)?s.fps.toFixed(1):'—');});
 window.addEventListener('vision-result',e=>{
  const s=e.detail;if(!s.fresh||!Number.isFinite(s.elapsed_ms))return;
  lastResult=performance.now();history.push(s.elapsed_ms);if(history.length>60)history.shift();
  set('dash-processing',s.elapsed_ms.toFixed(1));set('dash-sequence','Кадр '+String(s.sequence));
  const mean=history.reduce((a,b)=>a+b,0)/history.length,sorted=[...history].sort((a,b)=>a-b);set('dash-mean',mean.toFixed(1)+' мс');set('dash-p95',sorted[Math.ceil(sorted.length*.95)-1].toFixed(1)+' мс');
  const max=Math.max(80,...history)*1.15,points=history.map((v,i)=>[i*900/59,88-v/max*80]);const d=points.map(([x,y],i)=>(i?'L':'M')+x.toFixed(1)+' '+y.toFixed(1)).join(' ');document.getElementById('dash-chart').setAttribute('d',d);document.getElementById('dash-chart-fill').setAttribute('d',points.length>1?d+' L'+points.at(-1)[0].toFixed(1)+' 90 L0 90 Z':'');set('dash-chart-scale','0–'+Math.ceil(max)+' мс');
 });
 setInterval(()=>{
  const fresh=running&&showHands&&performance.now()-lastResult<1200;
  set('dash-age',fresh?'Возраст ≤ '+document.getElementById('result-age').textContent:'Нет свежих точек');
  set('dash-hands',fresh?String(latestHands.length):'—');set('dash-rate',fresh?document.getElementById('result-rate').textContent.replace(' /с',''):'—');set('dash-rtt',running?document.getElementById('http-rtt').textContent.replace(' мс',''):'—');
  const hands=fresh?latestHands:[];const confidence=hands.filter(h=>Number.isFinite(h.confidence));set('dash-confidence',confidence.length?(confidence.reduce((a,h)=>a+h.confidence,0)/confidence.length*100).toFixed(0):'—');set('dash-hand-note',hands.length?hands.map(h=>h.side==='left'?'Левая':'Правая').join(' + '):fresh?'Покажите кисти камере':'Ожидание свежих данных');if(!fresh)set('dash-processing','—');
 },250);
})();
