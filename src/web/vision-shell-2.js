
// Local-only input playground: no model calls or system input generation.
(() => {
  const el = id => document.getElementById(id);
  const arena = el('pg-arena');
  const cards = [...arena.querySelectorAll('.pg-card')];
  let drag = null, clicks = 0, doubles = 0, drops = 0, topLayer = 10;
  const dock=document.createElement('div');dock.id='pg-control-dock';dock.hidden=true;
  const layout=document.querySelector('.layout');for(const panel of [...layout.children])if(!panel.classList.contains('playground'))dock.append(panel);document.body.append(dock);
  el('pg-controls').onclick=()=>{dock.hidden=!dock.hidden;el('pg-controls').setAttribute('aria-expanded',String(!dock.hidden));};
  el('pg-fullscreen').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await document.documentElement.requestFullscreen();}catch(e){status('Полный экран недоступен. Нажми F11.');}};
  document.addEventListener('fullscreenchange',()=>{el('pg-fullscreen').textContent=document.fullscreenElement?'Выйти из полного экрана':'На весь экран';});
  const status = text => { el('pg-status').textContent = text; };
  const counters = () => {
    el('pg-clicks').textContent = clicks;
    el('pg-doubles').textContent = doubles;
    el('pg-drops').textContent = drops;
  };
  function place(card, x, y) {
    card.style.left = Math.max(0, Math.min(x, arena.clientWidth - card.offsetWidth)) + 'px';
    card.style.top = Math.max(0, Math.min(y, arena.clientHeight - card.offsetHeight)) + 'px';
  }
  function cancelDrag() {
    if (!drag) return;
    const old = drag; drag = null;
    place(old.card, old.startX, old.startY);
    old.card.classList.remove('dragging');
    if (old.card.hasPointerCapture(old.id)) old.card.releasePointerCapture(old.id);
    status('Перетаскивание отменено.');
  }
  function checkDrop(card) {
    drops++;counters();
    if(!card.dataset.target){status('Объект перемещён.');return}
    const a = card.getBoundingClientRect();
    const target = el(card.dataset.target), b = target.getBoundingClientRect();
    const x = a.left + a.width / 2, y = a.top + a.height / 2;
    if (x >= b.left && x <= b.right && y >= b.top && y <= b.bottom) {
      const r = arena.getBoundingClientRect();
      place(card, b.left - r.left - arena.clientLeft + (b.width - a.width) / 2,
        b.top - r.top - arena.clientTop + (b.height - a.height) / 2);
      status('Попадание в зону!');
    } else status('Карточка отпущена. Перенесите её в зону того же цвета.');
  }
  for (const card of cards) {
    card.addEventListener('pointerdown', e => {
      if (e.button !== 0 || drag || (card.classList.contains('pg-window') && !e.target.closest('[data-drag-handle]'))) return;
      card.style.zIndex=String(++topLayer);
      e.preventDefault(); card.focus({preventScroll:true});
      drag = {card, id:e.pointerId, x:e.clientX, y:e.clientY,
        startX:card.offsetLeft, startY:card.offsetTop};
      card.setPointerCapture(e.pointerId); card.classList.add('dragging');
      status('Удерживайте щипок и перемещайте карточку.');
    });
    card.addEventListener('pointermove', e => {
      if (!drag || drag.card !== card || drag.id !== e.pointerId) return;
      place(card, drag.startX + e.clientX - drag.x, drag.startY + e.clientY - drag.y);
    });
    card.addEventListener('pointerup', e => {
      if (!drag || drag.card !== card || drag.id !== e.pointerId) return;
      drag = null; card.classList.remove('dragging');
      if (card.hasPointerCapture(e.pointerId)) card.releasePointerCapture(e.pointerId);
      checkDrop(card);
    });
    card.addEventListener('pointercancel', cancelDrag);
    card.addEventListener('lostpointercapture', () => { if (drag?.card === card) cancelDrag(); });
    card.addEventListener('keydown', e => {
      if(e.target!==card && !e.target.hasAttribute('data-drag-handle'))return;
      const moves = {ArrowLeft:[-10,0],ArrowRight:[10,0],ArrowUp:[0,-10],ArrowDown:[0,10]};
      if (moves[e.key]) { e.preventDefault(); const [x,y]=moves[e.key]; place(card,card.offsetLeft+x,card.offsetTop+y); }
      else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); checkDrop(card); }
    });
  }
  for (const button of document.querySelectorAll('[data-pg-click]')) button.onclick = () => {
    clicks++; counters(); status('Щелчок: '+button.dataset.pgClick+'.');
    button.animate([{transform:'scale(.92)'},{transform:'scale(1)'}],{duration:140});
  };
  el('pg-double').ondblclick = () => { doubles++; counters(); status('Двойной щелчок засчитан.'); };
  el('pg-switch').onclick = () => {
    const button=el('pg-switch'), active=button.getAttribute('aria-pressed')!=='true';
    button.setAttribute('aria-pressed',String(active));button.textContent=active?'Включено':'Выключено';
    status(active?'Переключатель включён.':'Переключатель выключен.');
  };
  el('pg-range').oninput = () => { el('pg-range-value').value=el('pg-range').value; };
  el('pg-scroll').onscroll = () => {
    const box=el('pg-scroll'), max=box.scrollHeight-box.clientHeight;
    el('pg-scroll-value').textContent=(max>0?Math.round(box.scrollTop/max*100):0)+'%';
  };
  for (let i=1;i<=24;i++) {
    const row=document.createElement('p');row.textContent=String(i).padStart(2,'0')+' · '+
      ['Наведи курсор на эту область','Прокрути второй рукой или колёсиком','Проверь медленную прокрутку','Можно вернуться к началу'][i%4];
    el('pg-scroll').append(row);
  }
  el('pg-reset').onclick = () => {
    cancelDrag();clicks=doubles=drops=0;counters();
    cards.forEach(card=>{place(card,(arena.clientWidth-card.offsetWidth)*Number(card.dataset.x),(arena.clientHeight-card.offsetHeight)*Number(card.dataset.y));card.style.zIndex='2';});topLayer=10;
    el('pg-range').value=50;el('pg-range-value').value='50';el('pg-scroll').scrollTop=0;el('pg-scroll-value').textContent='0%';
    el('pg-switch').setAttribute('aria-pressed','false');el('pg-switch').textContent='Выключено';
    status('Площадка сброшена. Можно начинать.');
  };
  window.addEventListener('keydown',e=>{if(e.key==='Escape')cancelDrag();});
  window.addEventListener('blur',cancelDrag);
  window.addEventListener('resize',()=>{cancelDrag();for(const card of cards)place(card,card.offsetLeft,card.offsetTop);});
  el('pg-reset').click();
})();

