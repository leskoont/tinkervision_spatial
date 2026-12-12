
(() => {
  const $s=id=>document.getElementById('cs-'+id);
  const defaults={left:.1,top:.1,right:.9,bottom:.9,smoothing:.25,mirror:true,drag_delay_ms:700,pinch_on:.75,pinch_off:.45,timeout_ms:500};
  let dirty=false,loaded=false,busy=false,calibration=null,lastServer='',awaiting=null;
  const message=text=>{$s('status').textContent=text;};
  function read() {return {
    left:Number($s('left').value),top:Number($s('top').value),right:Number($s('right').value),bottom:Number($s('bottom').value),
    smoothing:1-Number($s('softness').value)/100,mirror:$s('mirror').checked,drag_delay_ms:Number($s('drag').value),pinch_on:Number($s('pinch-on').value)/100,pinch_off:Number($s('pinch-off').value)/100,timeout_ms:Number($s('timeout').value)
  };}
  function valid(s) {
    return [s.left,s.top,s.right,s.bottom].every(n=>Number.isFinite(n)&&n>=0&&n<=1)&&s.right-s.left>=.15&&s.bottom-s.top>=.15&&Number.isInteger(s.timeout_ms)&&s.timeout_ms>=200&&s.timeout_ms<=2000&&s.smoothing>=.05&&s.smoothing<=1&&s.pinch_off>=0&&s.pinch_on<=1&&s.pinch_on-s.pinch_off>=.1-1e-9&&Number.isInteger(s.drag_delay_ms)&&s.drag_delay_ms>=150&&s.drag_delay_ms<=2000;
  }
  function labels() {$s('timeout-value').textContent=$s('timeout').value+' мс';$s('softness-value').textContent=$s('softness').value+'%';$s('drag-value').textContent=$s('drag').value+' мс';$s('pinch-on-value').textContent=$s('pinch-on').value+'%';$s('pinch-off-value').textContent=$s('pinch-off').value+'%';}
  function fill(s) {$s('timeout').value=s.timeout_ms;for(const k of ['left','top','right','bottom'])$s(k).value=String(s[k]);$s('softness').value=Math.round((1-s.smoothing)*100);$s('mirror').checked=s.mirror;$s('drag').value=s.drag_delay_ms;$s('pinch-on').value=Math.round(s.pinch_on*100);$s('pinch-off').value=Math.round(s.pinch_off*100);labels();}
  for(const k of ['left','top','right','bottom','softness','mirror','drag','pinch-on','pinch-off','timeout'])$s(k).addEventListener('input',()=>{dirty=true;awaiting=null;labels();message('Есть изменения. Для применения нажмите кнопку.');});
  function buttons() {
    $s('apply').disabled=busy||!!calibration||!loaded;
    $s('calibrate').disabled=busy||!!calibration||!loaded;
    $s('cancel').hidden=!calibration;
    $s('default').disabled=busy||!!calibration;
  }
  $s('default').onclick=()=>{fill(defaults);dirty=true;message('Стандартные значения подготовлены. Нажмите «Применить».');};
  $s('apply').onclick=async()=>{
    const settings=read();if(!valid(settings)){message('Проверьте границы и пороги щипка (разница не менее 10%).');return;}
    busy=true;buttons();
    try {
      if(!await sendControl('disarm')){message('Не удалось отключить управление. Настройки не отправлены.');return;}
      if(!await sendControl('settings',{settings})){message('Не удалось сохранить настройки на плате.');return;}
      dirty=false;fill(controlState.settings);lastServer=JSON.stringify(controlState.settings);awaiting=controlState.generation;
      message('Сохранено на плате. Ожидаем подтверждение клиента…');
    }finally{busy=false;buttons();}
  };
  const quantile=(a,p)=>{const s=[...a].sort((a,b)=>a-b);return s[Math.floor((s.length-1)*p)];};
  $s('calibrate').onclick=async()=>{
    if(!running||!showHands){message('Включите камеру и отображение кистей.');return;}
    if(!controlState||latestHands.filter(h=>h.side===controlState.leading).length!==1){message('Покажите выбранную ведущую кисть целиком.');return;}
    busy=true;buttons();
    try {if(!await sendControl('disarm'))return;calibration={start:performance.now(),side:controlState.leading,sequence:null,x:[],y:[]};$s('show-bounds').checked=true;message('Сбор начат: проведите ладонью по краям удобной области.');}
    finally{busy=false;buttons();}
  };
  $s('cancel').onclick=()=>{calibration=null;buttons();message('Сбор отменён. Сохранённые настройки не изменены.');};
  window.drawCalibrationBounds=ctx=>{
    if(!$s('show-bounds').checked)return;const s=read();if(!valid(s))return;
    ctx.save();ctx.strokeStyle='#ffc46b';ctx.lineWidth=2;ctx.setLineDash([8,5]);ctx.strokeRect(s.left*640,s.top*480,(s.right-s.left)*640,(s.bottom-s.top)*480);ctx.restore();
  };
  setInterval(()=>{
    if(controlState?.settings){const key=JSON.stringify(controlState.settings);if(!loaded||(!dirty&&!calibration&&key!==lastServer)){fill(controlState.settings);lastServer=key;loaded=true;if(awaiting===null)message('Настройки платы загружены.');}}
    if(awaiting!==null&&controlState?.client_connected&&controlState.client_generation===awaiting){awaiting=null;message('Настройки применены клиентом. Управление выключено.');}
    if(calibration){
      const c=calibration;if(!running||!showHands||controlState?.leading!==c.side||controlState?.requested){calibration=null;message('Сбор остановлен: режим управления изменился.');buttons();return;}
      const hands=latestHands.filter(h=>h.side===c.side&&h.confidence>=.6);
      if(lastDrawSequence!==c.sequence){c.sequence=lastDrawSequence;if(hands.length===1){c.x.push(hands[0].x);c.y.push(hands[0].y);}}
      const left=8-(performance.now()-c.start)/1000;
      if(left>0)message('Двигайте ладонь по краям: '+Math.ceil(left)+' с · образцов '+c.x.length);
      else {
        calibration=null;
        if(c.x.length<20){message('Мало свежих образцов. Покажите кисть и повторите.');buttons();return;}
        const draft={...read(),left:quantile(c.x,.02),right:quantile(c.x,.98),top:quantile(c.y,.02),bottom:quantile(c.y,.98)};
        if(!valid(draft)){message('Область слишком узкая. Повторите с движениями по обеим осям.');buttons();return;}
        fill(draft);dirty=true;message('Область собрана. Проверьте границы и нажмите «Применить».');
      }
    }
    buttons();
  },100);
})();

