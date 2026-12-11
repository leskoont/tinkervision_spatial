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
