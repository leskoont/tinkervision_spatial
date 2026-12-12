
// Visual-only pinch trainer; never sends mouse or control events.
(() => {
 const get=id=>document.getElementById(id);
 let phase='lost',started=0,lastSequence=null,lastChange=0,count=0,ready=false;
 function update() {
  const now=performance.now();
  const valid=running&&showHands&&controlState&&latestHands.filter(h=>h.side===controlState.leading&&h.confidence>=.6&&Number.isFinite(h.pinch));
  const hand=valid&&valid.length===1?valid[0]:null;
  if(lastSequence!==lastDrawSequence){lastSequence=lastDrawSequence;lastChange=now;}
  const fresh=hand&&now-lastChange<350;
  let text='Покажи выбранную руку', detail='Ожидание свежих данных';
  if(!fresh){phase='lost';ready=false;started=0;get('gt-value').textContent='—';get('gt-bar').style.width='0%';get('gt-hold').style.width='0%';}
  else {
   const value=Math.max(0,Math.min(1,hand.pinch));get('gt-value').textContent=Math.round(value*100)+'%';get('gt-bar').style.width=Math.round(value*100)+'%';
   const on=Number(get('gt-on').value)/100,off=Number(get('gt-off').value)/100;
   if(off>=on){phase='lost';ready=false;started=0;text='Проверь пороги';detail='Отпускание должно быть ниже нажатия';get('gt-hold').style.width='0%';}
   else {
    if(phase==='lost'){phase='open';ready=false;started=0;}
    if(phase==='open'&&value<=off)ready=true;
    if(phase==='open'&&ready&&value>=on){phase='pinched';started=now;count++;get('gt-count').textContent=String(count);}
    if(phase==='pinched'&&value<=off){phase='open';started=0;ready=true;}
    const delay=controlState.settings?.drag_delay_ms||700,hold=phase==='pinched'?Math.min(1,(now-started)/delay):0;
    get('gt-hold').style.width=Math.round(hold*100)+'%';
    if(phase==='pinched'){text=hold>=1?'Удержание: можно перетаскивать':'Щипок';detail=hold>=1?'Разожми пальцы, чтобы отпустить':'Удерживай ещё '+Math.max(0,Math.ceil(delay-(now-started)))+' мс';}
    else {text=ready?'Готов к щипку':'Разожми пальцы';detail='Нажатие ≥ '+Math.round(on*100)+'% · отпускание ≤ '+Math.round(off*100)+'%';}
   }
  }
  get('gt-state').textContent=text;get('gt-detail').textContent=detail;
 }
 get('gt-reset').onclick=()=>{count=0;get('gt-count').textContent='0';phase='lost';ready=false;started=0;};
 setInterval(update,50);update();
})();

