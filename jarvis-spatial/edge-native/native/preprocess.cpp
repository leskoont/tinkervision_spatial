#include <cstddef>
#include <cstdint>
#include <algorithm>
#include <arm_neon.h>

// RGB8 -> RGB float32. Same arithmetic order and zero padding as Rust.
// Compile without floating-point contraction or fast-math.
extern "C" int tinker_warp_rgb(const uint8_t* rgb, size_t bytes, size_t w,
 size_t h, const float* m, size_t n, float* out, size_t count) {
 if (!rgb || !m || !out || !w || !h || w>2048 || h>2048 ||
     !n || n>1024 || bytes!=w*h*3 || count!=n*n*3) return -1;
 if(n%4) return -2;
 for(size_t y=0;y<n;++y) for(size_t x=0;x<n;x+=4){
  const float xs[4]={float(x),float(x+1),float(x+2),float(x+3)};
  const auto xx=vld1q_f32(xs);
  auto px=vaddq_f32(vaddq_f32(vmulq_n_f32(xx,m[0]),vdupq_n_f32(m[1]*float(y))),vdupq_n_f32(m[2]));
  auto py=vaddq_f32(vaddq_f32(vmulq_n_f32(xx,m[3]),vdupq_n_f32(m[4]*float(y))),vdupq_n_f32(m[5]));
  const auto valid=vandq_u32(vandq_u32(vcgeq_f32(px,vdupq_n_f32(0)),vcltq_f32(px,vdupq_n_f32(float(w)))),vandq_u32(vcgeq_f32(py,vdupq_n_f32(0)),vcltq_f32(py,vdupq_n_f32(float(h)))));
  if(vmaxvq_u32(valid)==0){
   const float32x4_t zero=vdupq_n_f32(0);float32x4x3_t z={{zero,zero,zero}};
   vst3q_f32(out+3*(y*n+x),z);continue;
  }
  const bool interior=vminvq_u32(valid)==UINT32_MAX && vmaxvq_f32(px)<float(w-1) && vmaxvq_f32(py)<float(h-1);
  float cx[4],cy[4],dx[4],dy[4],a[3][4],b[3][4],d[3][4],e[3][4];
  vst1q_f32(cx,px);vst1q_f32(cy,py);
  for(size_t k=0;k<4;++k){
   // Reject NaN as well as out-of-bounds before converting/indexing.
   if(!interior && !(cx[k]>=0 && cy[k]>=0 && cx[k]<float(w) && cy[k]<float(h))){
    dx[k]=dy[k]=0;for(size_t c=0;c<3;++c)a[c][k]=b[c][k]=d[c][k]=e[c][k]=0;continue;
   }
   float fx=interior?cx[k]:std::min(cx[k],float(w-1)),fy=interior?cy[k]:std::min(cy[k],float(h-1));
   size_t x0=size_t(fx),y0=size_t(fy),x1=interior?x0+1:std::min(x0+1,w-1),y1=interior?y0+1:std::min(y0+1,h-1);
   dx[k]=fx-float(x0);dy[k]=fy-float(y0);
   const auto pa=rgb+3*(y0*w+x0),pb=rgb+3*(y0*w+x1),pd=rgb+3*(y1*w+x0),pe=rgb+3*(y1*w+x1);
   for(size_t c=0;c<3;++c){a[c][k]=pa[c];b[c][k]=pb[c];d[c][k]=pd[c];e[c][k]=pe[c];}
  }
  auto vx=vld1q_f32(dx),vy=vld1q_f32(dy);
  auto ix=vsubq_f32(vdupq_n_f32(1),vx),iy=vsubq_f32(vdupq_n_f32(1),vy);
  float32x4x3_t result;
  for(size_t c=0;c<3;++c){
   auto top=vaddq_f32(vmulq_f32(vld1q_f32(a[c]),ix),vmulq_f32(vld1q_f32(b[c]),vx));
   auto bottom=vaddq_f32(vmulq_f32(vld1q_f32(d[c]),ix),vmulq_f32(vld1q_f32(e[c]),vx));
   result.val[c]=vmulq_n_f32(vaddq_f32(vmulq_f32(top,iy),vmulq_f32(bottom,vy)),1.0f/255.0f);
  }
  vst3q_f32(out+3*(y*n+x),result);
 }
 return 0;
}
