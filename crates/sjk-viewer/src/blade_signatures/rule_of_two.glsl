// The Rule of Two: a Secret blade (Sol, 01/12/2026), red and Sith to its bones. "Always two
// there are, no more, no less: a master and an apprentice." A bled crystal's blade, crimson and
// unstable, its edges crackling and spitting as if it could barely be held, the Sith Code
// burning up its face in runes. Two rings of Sith glyphs turn round it the opposite ways, the
// master's low, wide and slow, the apprentice's high, tight and quick. A shroud of the dark side
// hangs round it, black smoke in a deep red glow, and in it the two watch: a pair of yellow Sith
// eyes opens in the smoke, stares and is gone, and then the other. Crimson Force lightning
// crackles off it, more on a swing and a storm of it on a clash. Every 22 seconds, "peace is a
// lie": the runes blaze white, both pairs of eyes open wide together, the rings flare and a ring
// of red force bursts out from it. Its swings shed embers, its trail is Ragnos's black and
// crimson.
// @part Bled crystal
// @part Sith runes
// @part Dark shroud
// @part The watchers
// @part Sith lightning
// @part Embers
// @arcs Sith lightning
// @petals {"part":5,"kind":"ember","per_unit":0.08,"life":1.6,"size":0.8,"fall":0.0,"drift":8.0,"rise":10.0,"fling":0.05}
// @trail ragnos
// @room 10
// @solid 1
// @palette {"corona.rim_cool":[0.6,0.0,0.02],"corona.rim_hot":[1.0,0.06,0.05],"corona.inner":[1.0,0.3,0.28],"core.white":[1.0,0.86,0.84],"core.fringe_cool":[0.9,0.02,0.03],"core.fringe_hot":[1.0,0.28,0.24],"light.color":[1.0,0.06,0.05],"trail":[0.85,0.03,0.04]}

const vec3 RT_RED = vec3(1.0, 0.04, 0.04);
const vec3 RT_HOT = vec3(1.0, 0.45, 0.38);
const vec3 RT_DEEP = vec3(0.38, 0.0, 0.02);
const vec3 RT_BLACK = vec3(0.01, 0.003, 0.004);
const vec3 RT_GOLD = vec3(1.0, 0.78, 0.12);
const vec3 RT_EMBER = vec3(1.0, 0.32, 0.03);

// "Peace is a lie": 1 at the height of the surge every 22 seconds, rising fast and dying slowly
float rt_lie(){
  float q = rxMoment(22.0, 0.0, 3.2);
  if (q < 0.0) return 0.0;
  return smoothstep(0.0, 0.08, q)*(1.0 - smoothstep(0.35, 1.0, q));
}

// how far through the surge it is (0 to 1), -1 outside it
float rt_lieQ(){ return rxMoment(22.0, 0.0, 3.2); }

// how awake the dark side is: it gathers as the blade lights and dies as it goes out
float rt_wake(){
  if (uAge >= 2000.0) return 1.0 - smoothstep(2000.0, 2000.5, uAge);
  return smoothstep(0.1, 0.9, uAge);
}

// a Sith glyph in its cell (u, v from 0 to 1): four angular strokes between the points of a
// three by four lattice, chosen by the glyph's number; the distance to its nearest stroke
float rt_glyph(vec2 uv, float id){
  float d = 1e3;
  for (int i = 0; i < 4; i++){
    float fi = float(i);
    float a = floor(h11(id*7.31 + fi*3.7)*12.0);
    float c = floor(h11(id*2.17 + fi*9.1 + 4.0)*12.0);
    vec2 pa = vec2(mod(a, 3.0)*0.5, floor(a/3.0)/3.0);
    vec2 pc = vec2(mod(c, 3.0)*0.5, floor(c/3.0)/3.0);
    // a stroke from a point to itself is a dot, kept small; the rest are lines
    d = min(d, sdSeg(uv, pa*0.8 + 0.1, pc*0.8 + 0.1));
  }
  // every glyph has its spine, the long stroke Sith letters hang off
  d = min(d, sdSeg(uv, vec2(0.5, 0.1), vec2(0.5 - 0.3*(h11(id*5.5) - 0.5), 0.9)));
  return d;
}

// the blade: Sol's glow from the file in crimson, its light seething up it, its outline
// crackling and spitting as an unstable crystal's does, the Sith Code burning up its face
vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float l = lvl(g);
  float lie = rt_lie();
  vec3 col = recol(g, RT_RED)*1.3;
  // the seething: dark and bright grain flowing up through the light
  float n = fbm3(vec2(b.x*2.6/max(r, 0.2) + 3.0, b.y*0.3 - uTime*1.1));
  col *= 0.75 + 0.5*n;
  // the crackle: the outer glow torn by fast flickers, more toward its edge
  float edge = smoothstep(0.25, 1.0, abs(b.x)/max(r, 0.2));
  float crack = vn(vec2(b.y*2.3 + (b.x > 0.0 ? 0.0 : 17.0), uTime*14.0));
  crack = smoothstep(0.45, 0.95, crack);
  col *= mix(1.0, 0.65 + 1.1*crack, edge*part(0.0));
  col += RT_HOT*l*crack*edge*0.35*part(0.0);
  // the Sith Code: runes climbing the blade's face, burning hot, white in the surge
  if (part(1.0) > 0.5 && b.y > 1.2 && b.y < uLength - 0.8 && abs(b.x) < r*0.9){
    float cell = 1.5;
    float y = b.y/cell - uTime*0.12;
    float id = floor(y);
    vec2 uv = vec2(b.x/(max(r, 0.2)*1.1) + 0.5, fract(y));
    float d = rt_glyph(uv, id)*cell;
    float w = 0.07 + 0.04*lie;
    float rune = 1.0 - smoothstep(w, w + max(px, 0.02), d);
    rune *= 0.6 + 0.4*vn(vec2(id*3.0, uTime*2.0));
    col += mix(RT_HOT, vec3(1.0, 0.95, 0.9), lie)*rune*l*(0.7 + 1.3*lie);
  }
  col *= 1.0 + 0.6*lie;
  return col;
}
vec3 sig_core(vec3 c, vec2 b, float px){ return c*vec3(1.0, 0.55, 0.5)*(0.9 + 0.5*rt_lie()); }

// the bled crystal's fracture: a thin black seam down the blade's middle, broken and
// flickering, lit red from inside, closing in the surge as the light floods it
vec4 sig_solid(vec4 o, vec2 b, float px){
  float L = uLength;
  if (part(0.0) < 0.5 || b.y < 0.8 || b.y > L*0.95) return o;
  float wob = 0.05*sin(b.y*1.7 + uTime*0.9) + 0.04*(vn(vec2(b.y*3.0, uTime*3.0)) - 0.5);
  float half = (0.022 + 0.015*vn(vec2(b.y*0.8, 5.0)))*(1.0 - rt_lie());
  float cov = 1.0 - smoothstep(half, half + max(px, 0.015), abs(b.x - wob));
  // broken into lengths, as a crack runs
  cov *= smoothstep(0.45, 0.6, vn(vec2(b.y*0.45 - uTime*0.05, 9.0)));
  cov *= smoothstep(0.8, 1.6, b.y)*(1.0 - smoothstep(L*0.85, L*0.95, b.y))*rt_wake();
  if (cov <= 0.0) return o;
  vec3 col = mix(RT_BLACK, RT_DEEP, 0.4*vn(vec2(b.y*2.0, uTime*4.0)));
  return vec4(mix(o.rgb, col, cov*0.6), max(o.a, cov*0.6));
}

// one ring of glyphs on a shell R round the blade at height yc, h tall, n glyphs round it,
// turning at spin turns a second; its light where the ray crosses the shell
vec3 rt_ring(vec3 ro, vec3 rd, float px, float R, float yc, float h, float n, float spin, float seed, float bright){
  vec3 acc = vec3(0.0);
  vec2 ts = shT(ro, rd, R);
  if (ts.y <= 0.0) return acc;
  float lie = rt_lie();
  for (int k = 0; k < 2; k++){
    float t = k == 0 ? ts.x : ts.y;
    vec2 q;
    float w = shAt(ro, rd, R, t, yc - h, yc + h, 0.25, q);
    if (w <= 0.0) continue;
    float u = fract(q.x + uClock*spin)*n;
    float id = floor(u) + seed;
    vec2 uv = vec2(fract(u), (q.y - (yc - h))/(2.0*h));
    // the glyph's cell is 2 pi R / n units wide
    float cw = 6.2832*R/n;
    float d = rt_glyph(vec2(uv.x, uv.y), id)*cw;
    float line = 1.0 - smoothstep(0.08, 0.08 + max(px*1.5, 0.03), d);
    float glow = halo(d, 0.35);
    // the far side is seen through the smoke, dimmer
    float far = k == 0 ? 1.0 : 0.45;
    // the glyphs kindle one after another round the ring and fade again
    float live = 0.55 + 0.45*sin(id*2.4 + uClock*1.7);
    vec3 hot = mix(RT_HOT, vec3(1.0, 0.92, 0.85), lie);
    acc += (hot*line*1.1 + RT_RED*glow*0.55)*w*far*live*(bright + 1.6*lie);
    // two thin bands of light hem the ring
    float hem = min(abs(q.y - (yc - h*0.98)), abs(q.y - (yc + h*0.98)));
    acc += RT_RED*halo(hem, 0.07)*0.6*w*far*(1.0 + lie);
  }
  return acc*roomFade(R);
}

// where a pair of watching eyes is, and how open (w): each pair opens at its own place round the
// blade in turn, stares and closes; in the surge both stare wide at once
vec4 rt_eyes(float i){
  float L = uLength;
  float period = 9.0;
  float clock = uClock/period + i*0.5 + uSeed;
  float k = floor(clock), q = fract(clock);
  float open = smoothstep(0.05, 0.15, q)*(1.0 - smoothstep(0.42, 0.52, q));
  // a slow blink while it stares
  open *= 1.0 - (1.0 - smoothstep(0.0, 0.03, abs(q - 0.3)));
  float lie = rt_lie();
  open = max(open, lie);
  float a = h11(k*3.7 + i*11.0) + (lie > 0.0 ? i*0.5 : 0.0);
  float R = i < 0.5 ? 6.5 : 5.0;
  float y = L*(i < 0.5 ? 0.72 : 0.45) + 2.0*(h11(k*5.1 + i) - 0.5);
  return vec4(around(R, a, y), open);
}

// one Sith eye in the pair's plane (x across, y up): an almond slanted down to the nose, a
// yellow iris ringed with red-orange round a slit; rgb and how much it covers
vec4 rt_eye(vec2 q, float side, float open, float px){
  q.x *= side;
  q = rot(-0.38)*q;
  float hgt = 0.26*open + 0.005;
  // the almond: where two circles cross, its height shrinking as the lid falls
  float k = (0.25 + hgt*hgt)/(2.0*max(hgt, 0.005));
  float lens = max(length(q - vec2(0.0, hgt - k)), length(q - vec2(0.0, -hgt + k))) - k;
  float cov = fillD(lens, px);
  if (cov <= 0.0) return vec4(0.0);
  float rr = length(q*vec2(1.0, 1.2));
  vec3 col = mix(RT_GOLD*1.6, vec3(1.0, 0.25, 0.02)*1.3, smoothstep(0.08, 0.2, rr));
  col = mix(col, RT_RED, smoothstep(0.22, 0.32, rr));
  // the slit
  float slit = fillD(sdEll(q, vec2(0.035, 0.2)), px);
  col = mix(col, RT_BLACK, slit);
  return vec4(col, cov);
}

// the watchers: the pairs of eyes drawn facing the camera
vec4 rt_watchers(vec3 ro, vec3 rd, float px){
  vec4 res = vec4(0.0);
  for (int i = 0; i < 2; i++){
    float fi = float(i);
    vec4 e = rt_eyes(fi);
    if (e.w < 0.02) continue;
    float size = fi < 0.5 ? 2.6 : 2.0;
    float t;
    float d = rayPt(ro, rd, e.xyz, t);
    if (d > size*1.4) continue;
    vec3 fu = normalize(cross(rd, abs(rd.y) < 0.9 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0)));
    vec3 fw = cross(fu, rd);
    vec3 q3 = ro + rd*t - e.xyz;
    vec2 q = vec2(dot(q3, fu), dot(q3, fw))/size;
    vec4 l = rt_eye(q - vec2(-0.42, 0.0), -1.0, e.w, px/size);
    vec4 r = rt_eye(q - vec2(0.42, 0.0), 1.0, e.w, px/size);
    vec4 c = l.a > r.a ? l : r;
    float a = c.a*roomAt(e.xyz);
    res = vec4(mix(res.rgb, c.rgb, a), max(res.a, a));
  }
  return res;
}

// the shroud's red glow, the glyph rings, the lightning and the surge's ring of force
vec3 sig_vol(vec3 ro, vec3 rd, float px){
  float L = uLength;
  vec3 fx = vec3(0.0);
  if (uFx <= 0.0 || fxNear(ro, rd, 0.0, L) > 16.0) return fx;
  float wake = rt_wake();
  float sw = clamp(uSwing, 0.0, 1.0), cl = clamp(uClash, 0.0, 1.0);
  float lie = rt_lie();
  if (part(2.0) > 0.5){
    fx += fxAura(ro, rd, 0.0, L, 4.5, RT_DEEP*1.5)*(0.8 + 0.8*lie);
    fx += fxMotes(ro, rd, px, 0.5, L, 0.8, 4.5, 24.0, 0.3, 29.0, RT_RED*1.2);
  }
  if (part(1.0) > 0.5){
    // the master's ring: low, wide, slow; the apprentice's: high, tight, quick, turning back
    fx += rt_ring(ro, rd, px, 4.2, L*0.3, 0.75, 12.0, 0.035, 0.0, 1.6);
    fx += rt_ring(ro, rd, px, 2.8, L*0.68, 0.55, 9.0, -0.07, 50.0, 1.4);
  }
  if (part(4.0) > 0.5){
    vec3 bolt = mix(RT_RED*2.2, vec3(1.0, 0.7, 0.75)*1.6, 0.25);
    fx += liveArcs(ro, rd, px, L*0.08, L*0.95, 3.0 + 3.0*sw + 4.0*cl + 5.0*lie, 4.5 + 2.5*cl + 2.0*lie, 2.0, 61.0, bolt);
  }
  if (part(2.0) > 0.5){
    // the surge's ring of red force bursting out, and a second one higher behind it
    float q = rt_lieQ();
    if (q >= 0.0){
      fx += fxShock(ro, rd, px, L*0.35, clamp(q*1.6, 0.0, 1.0), 7.5, RT_RED*1.6);
      fx += fxShock(ro, rd, px, L*0.7, clamp(q*1.6 - 0.15, 0.0, 1.0), 6.0, RT_RED*1.4);
    }
  }
  return fx*wake*uFx*tipFade(ro, rd)*hiltFade(ro, rd);
}

// the shroud: black smoke of the dark side rolling slowly up round the blade
vec4 sig_vol_solid(vec3 ro, vec3 rd, float px){
  if (uFx <= 0.0 || part(2.0) < 0.5 || fxNear(ro, rd, 0.0, uLength) > 16.0) return vec4(0.0);
  vec4 s = rxSmoke(ro, rd, 0.3, uLength + 1.5, 6.0, 0.9, 23.0, RT_BLACK*1.5, 1.3 + 0.5*rt_lie());
  s.a *= 0.75*uFx*rt_wake()*tipFade(ro, rd)*hiltFade(ro, rd);
  return s;
}

// the eyes' burning light round them
vec3 sig_orbit(vec3 ro, vec3 rd, float px){
  vec3 acc = vec3(0.0);
  if (uFx <= 0.0 || part(3.0) < 0.5) return acc;
  for (int i = 0; i < 2; i++){
    vec4 e = rt_eyes(float(i));
    if (e.w < 0.02) continue;
    float t;
    float d = rayPt(ro, rd, e.xyz, t);
    acc += (RT_EMBER*halo(d, 1.8)*0.55 + RT_RED*halo(d, 4.5)*0.3)*e.w*roomAt(e.xyz);
  }
  return acc*rt_wake()*uFx;
}

// the watchers, in three dimensions round the blade
vec4 sig_orbit_solid(vec3 ro, vec3 rd, float px){
  if (uFx <= 0.0 || part(3.0) < 0.5) return vec4(0.0);
  vec4 w = rt_watchers(ro, rd, px);
  w.a *= rt_wake()*uFx;
  return w;
}
