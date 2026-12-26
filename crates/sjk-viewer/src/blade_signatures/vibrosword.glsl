// The vibrosword of the Old Republic (Sol, 22/12/2026): the vibroblade's longer, heavier sister, a
// single edged sword whose point sweeps back into a hook, its motor's housing running on up its
// back. Slow and hot: long deep swings of the edge, in the gold of its coils.
// It turns with its wearer's hand. Lit, the motor crackles and the steel slides out of it hot; then
// the edge blurs into a string of lenses, their still points creeping along it, a beat running
// through it from the motor and up the seam of the fairing. A swing shakes it harder, a clash rings
// it and throws sparks.
// On the SJK hilt made for it (`sjk_hilts.rs`) the sword is a model, housing and all: this draws
// the steel coming out, then only the light on it (parts 6 and 7 off). The vibroblade's file is
// this one with its own outline, colours and measures, and no fairing.
// @part Vibrating edge
// @part Motor housing
// @part Shimmer on the steel
// @part Motor lightning
// @part Clash sparks
// @part Lit seam up its back
// @room 9
// @solid 1
// @solidnear 1
// @nearpull 3.5
// @moments own
// @trail forge
// @palette {"corona.rim_cool":[0.7,0.39,0.13],"corona.rim_hot":[1.0,0.93,0.74],"corona.inner":[1.0,0.93,0.74],"core.white":[1.0,1.0,1.0],"core.fringe_cool":[1.0,0.55,0.18],"core.fringe_hot":[1.0,0.93,0.74],"light.color":[1.0,0.7,0.34],"trail":[1.0,0.7,0.34]}

const vec3 VB_EDGE = vec3(1.0, 0.60, 0.20);
const vec3 VB_HOT = vec3(1.0, 0.95, 0.80);
const vec3 VB_ARC = vec3(1.0, 0.55, 0.22);

// ---- the outline, as the hilt's model has it (scripts/vibro_hilts.py in the hub's repository:
// change it on both sides), on a blade of 40 units
float vb_y(float y){ return y*40.0/uLength; }
float vb_edge(float y){ float t = clamp((y - 33.0)/7.0, 0.0, 1.0); return 0.95 - 3.8*(0.1*t + 0.9*t*t*t); }
float vb_spine(float y){ float t = clamp((y - 33.0)/7.0, 0.0, 1.0); return -0.95 - 1.9*t*sqrt(t); }
// where the fairing up its back ends, across
float vb_seam(float y){
  if (y < 16.0) return mix(0.1, -0.32, clamp((y - 7.5)/8.5, 0.0, 1.0));
  if (y < 21.6) return mix(-0.32, -0.62, (y - 16.0)/5.6);
  // it ends there: the hook is all steel
  return y > 23.2 ? -9.0 : mix(-0.62, -1.1, (y - 21.6)/1.6);
}
float vb_age(){ return uAge >= 2000.0 ? 1000.0 : uAge; }
// on its own hilt the steel is a model, always there: only the light on it is drawn then
bool vb_model(){ return part(7.0) < 0.5; }
// on its own hilt the housing is a model; on any other the blade draws a short one, if it may
bool vb_own(){ return part(6.0) < 0.5; }
bool vb_housed(){ return part(6.0) > 0.5 && part(1.0) > 0.5; }
// how high the steel comes out of what holds it
float vb_mouth(float x){
  if (vb_own()) return mix(8.55, 12.3, 1.0 - smoothstep(-0.75, 0.55, x));
  return vb_housed() ? 3.1 : 0.0;
}
// how far the steel still is down in the housing: it slides out as the motor spins up
float vb_down(){ if (vb_model()) return 0.0; float q = clamp((vb_age() - 0.12)/0.95, 0.0, 1.0); q = 1.0 - q; return q*q*q*uLength; }

// ---- the vibration: the edge swings too fast to see, so what shows is where it dwells, a string
// of lenses between the still points, which creep along it
// how hard it shakes at height y: idling, on a swing, rung by a clash, and as it starts
float vb_shake(float y){
  float L = uLength;
  float a = 0.20 + 0.28*clamp(uSwing, 0.0, 1.0);
  // the motor's beat, running from the housing to the point
  float at = mod(uClock*17.0, 54.0) - 4.0;
  a += 0.26*halo(abs(y - at), 3.4);
  if (uClashT < 1.4){
    // struck, it rings: two fronts run out from the blow and die away
    float front = abs(abs(y - L*0.55) - uClashT*46.0);
    a += (0.5*halo(front, 4.0) + 0.22)*exp(-uClashT*3.2);
  }
  float up = vb_age() - 0.35;
  a += 0.42*smoothstep(0.0, 0.3, up)*exp(-max(up, 0.0)*1.9);
  // held fast at the housing, and the very point is still
  return a*smoothstep(0.0, 5.0, y - vb_mouth(0.0))*(1.0 - smoothstep(L - 2.2, L - 0.3, y))*part(0.0);
}
float vb_wave(float y){
  float t = uClock;
  return 0.74*sin(y*0.86 + t*0.55) + 0.36*sin(y*1.49 - t*0.8 + 1.0);
}
// The blurred edge at `q` out from the still one: its body (x), its two bright limits (y), and the
// edge itself as the eye just catches it (z).
vec3 vb_blur(float q, float y, float px){
  float s = vb_shake(y), w = vb_wave(y), a = s*abs(w);
  float fine = 0.028 + 0.6*px;
  float body = (1.0 - smoothstep(a - fine, a + fine, abs(q)))*smoothstep(0.0, 0.08, a);
  float rim = halo(abs(abs(q) - a), fine)*smoothstep(0.02, 0.10, a);
  float now_ = halo(abs(q - s*w*sin(uClock*31.0)), fine);
  // a pixel wider than the lines only dims them
  float dim = min(1.0, 0.05/max(px, 0.001) + 0.35);
  return vec3(body, rim*dim, now_*dim);
}

// ---- the steel
vec3 vb_sky(vec3 r, float rough){
  float h = r.x*0.55 + r.y*0.45 + r.z*0.36;
  vec3 c = mix(vec3(0.22, 0.25, 0.30), vec3(0.70, 0.76, 0.84), smoothstep(-0.65, 0.75, h));
  c += vec3(0.42, 0.43, 0.44)*halo(abs(h - 0.5), 0.14 + rough);
  c += vec3(0.14, 0.18, 0.26)*halo(abs(h + 0.4), 0.10 + rough);
  // the game brightens what it draws
  return c*c*0.6;
}
// Where the ray meets the steel: a prism whose edge and spine follow the outline (found again
// round the height it is met at), one side ground to an edge. Cover, the place, the normal and how
// far across it is (0 the spine, 1 the edge).
float vb_blade(vec3 ro, vec3 rd, float px, out vec3 p, out vec3 n, out float u){
  float s;
  float down = vb_down();
  raySegRaw(ro, rd, vec3(0.0), vec3(0.0, uLength, 0.0), s);
  float y = s*uLength, cover = 0.0;
  p = vec3(0.0);
  n = vec3(0.0, 0.0, 1.0);
  u = 0.0;
  for (int i = 0; i < 3; i++){
    float yy = clamp(vb_y(y + down), 0.0, 39.9);
    float xs = vb_spine(yy), xe = vb_edge(yy), w = max(xe - xs, 0.02);
    float th = 0.27*clamp(w/0.9, 0.0, 1.0), xb = xs + 0.56*w;
    float tn = 0.0, tf = 1e5;
    bool miss = false;
    for (int j = 0; j < 5; j++){
      float f = float(j), sz = mod(f, 2.0) < 0.5 ? 1.0 : -1.0;
      vec3 m = vec3(-1.0, 0.0, 0.0);
      float c = -xs;
      if (f > 0.5 && f < 2.5){ m = vec3(0.0, 0.0, sz); c = th; }
      if (f > 2.5){ vec2 e = normalize(vec2(th, xe - xb)); m = vec3(e.x, 0.0, e.y*sz); c = e.x*xe; }
      float den = dot(m, rd), num = c - dot(m, ro);
      if (abs(den) < 1e-5){ if (num < 0.0) miss = true; continue; }
      float t = num/den;
      if (den < 0.0){ if (t > tn){ tn = t; n = m; } } else tf = min(tf, t);
    }
    p = ro + rd*tn;
    y = p.y;
    u = (p.x - xs)/w;
    float soft = 0.01 + 0.7*px;
    cover = miss ? 0.0 : smoothstep(-0.2*soft, soft, tf - tn);
  }
  float soft = 0.02 + px;
  float m = vb_mouth(p.x);
  return cover*smoothstep(m - soft, m + soft, p.y)*(1.0 - smoothstep(-soft, soft, p.y + down - uLength));
}
vec3 vb_steel(vec3 p, vec3 n, float u, vec3 rd, float px){
  float y = vb_y(p.y + vb_down());
  float ground = smoothstep(0.55, 0.57, u);
  vec3 m = n;
  // the groove by the spine, and a face never quite flat
  float g = (1.0 - smoothstep(0.07, 0.085, abs(u - 0.275)))*(1.0 - smoothstep(28.5, 31.0, y));
  m.x += 0.30*(u - 0.275)/0.085*g + 0.015*sin(y*0.6) ;
  m.y += 0.014*sin(y*0.31 + 2.0);
  vec3 c = vb_sky(reflect(rd, normalize(m)), 0.05);
  float close_ = 1.0 - smoothstep(0.02, 0.09, px);
  c *= 1.0 + close_*0.16*(mix(vn(vec2(u*50.0, y*1.1)), vn(vec2(u*4.0, y*24.0)), ground) - 0.5);
  c *= mix(0.80, 1.0, ground)*(1.0 - 0.35*g);
  // the temper line, bright beyond it, and the honed edge
  float line = 0.70 + 0.02*sin(y*1.3) + 0.012*sin(y*3.1 + 1.0);
  c *= 1.0 + 0.45*smoothstep(line - 0.012, line + 0.012, u)*step(0.02, u);
  c += vec3(0.20, 0.22, 0.26)*smoothstep(0.93, 0.98, u);
  if (p.x < vb_seam(y)){
    c = vb_sky(reflect(rd, normalize(n + vec3(0.2*(p.x + 0.6), 0.0, 0.0))), 0.12)*vec3(1.15, 0.60, 0.27) + vec3(0.04, 0.018, 0.006);
  }
  // it leaves the motor hot, and cools as it goes
  float hot = exp(-max(p.y - vb_mouth(p.x), 0.0)*0.16)*(1.0 - smoothstep(0.9, 1.6, vb_age()))*smoothstep(0.05, 0.3, vb_age());
  c = mix(c, vec3(1.0, 0.42, 0.10)*1.1, 0.75*hot);
  return c;
}

// ---- a short motor housing, for a hilt that has none: rounded bands of bronze round lit coils,
// an oval in section (its depth drawn out until it is a circle), closed by a collar
vec4 vb_housing(vec3 ro, vec3 rd, float px){
  const float R = 1.16, K = 1.62, LOW = -0.25, TOP = 3.15;
  vec2 o = vec2(ro.x, ro.z*K), d = vec2(rd.x, rd.z*K);
  float dd = max(dot(d, d), 1e-5), od = dot(o, d);
  // the nearest the ray comes to its axis says how much of the pixel it covers
  float miss = length(o - d*(od/dd));
  float cover = 1.0 - smoothstep(R - px, R + px, miss);
  if (cover <= 0.0) return vec4(0.0);
  float t = (-od - sqrt(max(od*od - dd*(dot(o, o) - R*R), 0.0)))/dd;
  vec3 p = ro + rd*t;
  vec3 n = normalize(vec3(p.x, 0.0, p.z*K*K));
  bool cap = false;
  if (p.y > TOP || p.y < LOW){
    // over an end: its flat is met inside the oval, or nothing is
    float end = p.y > TOP ? TOP : LOW;
    if (abs(rd.y) < 1e-4) return vec4(0.0);
    t = (end - ro.y)/rd.y;
    p = ro + rd*t;
    if (t < 0.0 || length(vec2(p.x, p.z*K)) > R) return vec4(0.0);
    n = vec3(0.0, end > 1.0 ? 1.0 : -1.0, 0.0);
    cap = true;
  }
  float at = (p.y - LOW)/(TOP - LOW)*4.0, band = fract(at) - 0.5;
  float gap = cap ? 1.0 : 1.0 - smoothstep(0.31, 0.34 + 0.5*px, abs(band));
  if (at > 3.0) gap = 1.0;
  vec3 m = cap ? n : normalize(n + vec3(0.0, band*1.5, 0.0));
  vec3 c = vb_sky(reflect(rd, m), 0.12)*vec3(1.35, 0.70, 0.31) + vec3(0.035, 0.015, 0.005);
  c *= 1.0 - 0.45*smoothstep(0.2, 0.34, abs(band))*(cap ? 0.0 : 1.0);
  // its end is dark iron inside a bronze rim, not a mirror of the sky
  if (cap){
    float r = length(vec2(p.x, p.z*K))/R;
    c = mix(vec3(0.028, 0.026, 0.028), min(c, vec3(0.42, 0.22, 0.09)), smoothstep(0.76, 0.84, r));
  }
  vec3 coil = mix(vec3(1.0, 0.24, 0.04), vec3(1.0, 0.55, 0.2), 0.5 + 0.5*sin(p.x*11.0 + p.z*7.0 + uClock*6.0))*(0.78 + 0.22*sin(uClock*8.8));
  return vec4(mix(coil*0.8, c, gap), cover);
}

// The light on the steel and off its edge, as a layer over it: where the vibration shows.
vec4 vb_light(vec3 ro, vec3 rd, float px){
  if (abs(rd.z) < 0.05) return vec4(0.0);
  vec3 p = ro - rd*ro.z/rd.z;
  float down = vb_down();
  float y = vb_y(p.y + down);
  if (p.y < vb_mouth(p.x) || y > 40.0) return vec4(0.0);
  float ppx = px/max(abs(rd.z), 0.2), xs = vb_spine(y), xe = vb_edge(y);
  vec3 e = vb_blur(p.x - xe, p.y, ppx), s = vb_blur((p.x - xs)*1.6, p.y, ppx);
  float beat = clamp(vb_shake(p.y)*2.2, 0.0, 1.0);
  vec4 o = vec4(0.0);
  float lit = clamp(e.x*0.20 + e.y*(0.45 + 0.5*beat) + e.z*0.55 + s.y*0.22*beat + s.x*0.05, 0.0, 1.0);
  vec3 c = mix(VB_EDGE, VB_HOT, clamp(e.z*0.8 + e.y*0.5*beat, 0.0, 1.0));
  o = vec4(c*lit, lit);
  float u = (p.x - xs)/max(xe - xs, 0.05);
  if (part(2.0) > 0.5 && u > 0.0 && u < 1.0){
    // the shimmer: fringes of light racing up the ground face, close together, brighter on a beat
    float f = 0.5 + 0.5*sin(y*4.1 + u*7.0 - uClock*13.0);
    float g = f*f*f*f*f*smoothstep(0.52, 0.62, u)*(0.04 + 0.15*beat);
    o = vec4(o.rgb + VB_EDGE*g*(1.0 - o.a), o.a + g*(1.0 - o.a));
  }
  if (part(5.0) > 0.5 && y < 23.0){
    // the coils' light in the fairing's seam, each beat of the motor climbing it
    float q = abs(p.x - vb_seam(y) - 0.03);
    float g = clamp((halo(q, 0.035 + 0.6*ppx) + 0.28*halo(q, 0.16))*(0.40 + 0.7*beat), 0.0, 1.0);
    o = vec4(o.rgb*(1.0 - g) + mix(vec3(1.0, 0.30, 0.07), VB_HOT, 0.6*beat*halo(q, 0.05))*g, o.a + g*(1.0 - o.a));
  }
  o *= smoothstep(0.1, 0.35, vb_age())*smoothstep(0.05, 0.3, abs(rd.z));
  return vec4(o.rgb/max(o.a, 0.001), clamp(o.a, 0.0, 1.0));
}

vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float L = uLength, d = rxOut(b, L - 1.0, 0.8);
  float cl = clamp(uClash, 0.0, 1.0), sw = clamp(uSwing, 0.0, 1.0);
  float a = 0.4 + 2.0*vb_shake(clamp(b.y, 0.0, L));
  vec3 c = VB_EDGE*(halo(d, 0.7)*0.05 + halo(d, 2.4)*0.016)*a*(1.0 + 0.6*sw + 1.2*cl);
  return c*smoothstep(-1.0, 1.5, b.y - vb_mouth(0.0))*step(vb_down(), L - b.y + 2.0)*tipFadeB(b)*roomFade(abs(b.x))*smoothstep(0.1, 0.5, vb_age());
}
vec3 sig_core(vec3 c, vec2 b, float px){ return vec3(0.0); }
// steel comes out of its housing with no light at the emitter to hide the hilt
vec3 sig_mouth(vec3 g){ return vec3(0.0); }

vec4 sig_vol_solid(vec3 ro, vec3 rd, float px){
  vec4 o = vec4(0.0);
  if (!vb_model()){
    vec3 p, n;
    float u;
    float a = vb_blade(ro, rd, px, p, n, u);
    if (a > 0.0) o = vec4(vb_steel(p, n, u, rd, px) + VB_EDGE*0.25*clamp(uClash, 0.0, 1.0), a);
  }
  vec4 l = vb_light(ro, rd, px);
  o = vec4(mix(o.rgb, l.rgb, l.a/max(l.a + o.a*(1.0 - l.a), 0.001)), l.a + o.a*(1.0 - l.a));
  if (vb_housed()){
    vec4 h = vb_housing(ro, rd, px);
    h.a *= rxLife(0.0, 0.12, 0.2);
    o = vec4(mix(o.rgb, h.rgb, h.a), max(o.a, h.a));
  }
  o.a *= uAge >= 2000.0 ? rxLife(0.0, 0.1, 0.3) : 1.0;
  return o;
}

vec3 sig_vol(vec3 ro, vec3 rd, float px){
  vec3 fx = vec3(0.0);
  float L = uLength;
  if (fxNear(ro, rd, 0.0, L) > 9.0) return fx;
  float m = vb_mouth(0.0), age = vb_age(), s;
  float edge = L*33.0/40.0;
  float d = raySegRaw(ro, rd, vec3(0.9, m, 0.0), vec3(0.9, edge, 0.0), s);
  float shake = vb_shake(mix(m, edge, s));
  float out_ = smoothstep(vb_down() - 1.0, vb_down() + 1.0, edge + 1.0 - mix(m, edge, s));
  fx += VB_EDGE*(halo(d, 0.26)*0.26 + halo(d, 0.9)*0.06)*(0.35 + 2.4*shake)*out_*smoothstep(0.1, 0.4, age);
  // Seen along its flat the steel is a dark line and hides its own edge: the edge's light spills
  // round it, so a blade that points its back at you is never out of sight.
  float thin = 1.0 - smoothstep(0.10, 0.42, abs(rd.z));
  if (thin > 0.0){
    float t, b = raySegRaw(ro, rd, vec3(0.0, m, 0.0), vec3(0.0, L - 1.0, 0.0), t);
    float y = mix(m, L - 1.0, t);
    float there = smoothstep(vb_down() - 1.0, vb_down() + 1.0, L - y);
    fx += (VB_HOT*halo(b, 0.17 + 0.5*px)*0.75 + VB_EDGE*halo(b, 0.5)*0.45)*(0.8 + 1.1*vb_shake(y))*thin*there*smoothstep(0.1, 0.4, age);
  }
  if (part(3.0) > 0.5){
    // the motor's own lightning at the housing's mouth: as it spins up, and now and then after
    float q = rxMoment(15.0, 4.0, 0.55);
    float k = max((1.0 - smoothstep(0.9, 1.5, age))*smoothstep(0.02, 0.1, age), q >= 0.0 ? sin(3.1416*q) : 0.0);
    if (k > 0.01) fx += liveArcs(ro, rd, px, m - 0.5, m + 8.0, 4.0, 1.7, 1.0, 3.0, VB_ARC)*k;
  }
  float cl = clamp(uClash, 0.0, 1.0);
  if (part(4.0) > 0.5 && cl > 0.01){
    float k = floor(uClock - uClashT);
    fx += rxSparkShower(ro, rd, px, vec3(0.6, L*0.55, 0.0), 1.0 - cl, 24.0, 6.0, k, vec3(1.0, 0.92, 0.7), vec3(1.0, 0.42, 0.08));
    fx += fxFlare(ro, rd, vec3(0.6, L*0.55, 0.0), px, 0.3, 4.5, 4.0, 0.4, VB_EDGE)*cl*cl;
  }
  return fx;
}
