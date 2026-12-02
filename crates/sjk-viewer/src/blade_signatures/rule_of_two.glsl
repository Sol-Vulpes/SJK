// The Rule of Two: a Secret blade (Sol, 01/12/2026), red and Sith to its bones. "Always two
// there are, no more, no less: a master and an apprentice." A bled crystal's blade, raw and
// barely held (Sol, 02/12/2026: anger, not runes): its light seethes and stutters, its edges are
// torn into spitting, crackling tongues that never sit still, sparks spit off it, and it shakes
// harder the angrier it gets, as a swing makes it. Up its middle runs a black heart as DOOM's
// does, ragged, shaking and cracked with red fire. A shroud of the dark side hangs round it,
// black smoke in a deep red glow with red sparks rising through it, and in it the two watch: a
// pair of yellow Sith eyes opens in the smoke, stares and is gone, and then the other. Crimson
// Force lightning crackles off it, more on a swing and a storm of it on a clash. Every 22
// seconds, "peace is a lie": its anger boils over, the blade flares and spits, the cracks in its
// heart blaze, both pairs of eyes open wide together and a ring of red force bursts out from it.
// Its swings shed black cinders burning red at their edges, its trail is Ragnos's black and
// crimson.
// @part Unstable blade
// @part Black heart
// @part Dark shroud
// @part The watchers
// @part Sith lightning
// @part Cinders
// @arcs Sith lightning
// @petals {"part":5,"kind":"doom","per_unit":0.07,"life":2.2,"size":1.0,"fall":0.0,"drift":10.0,"rise":14.0,"fling":0.05}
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

// its anger, 0 to 1: always simmering, flaring in fits of a second or two, up with a swing,
// boiling over in the surge
float rt_rage(){
  float fit = smoothstep(0.55, 0.85, vn(vec2(uTime*0.7 + uSeed*13.0, 7.0)));
  return clamp(0.25 + 0.45*fit + 0.5*clamp(uSwing, 0.0, 1.0) + rt_lie(), 0.0, 1.0);
}

// the blade's stutter: the whole light catching and dropping many times a second, harder in anger
float rt_stutter(float rage){
  float a = step(0.35, vn(vec2(uTime*23.0, 1.0)));
  float b = step(0.2, vn(vec2(uTime*41.0, 5.0)));
  return mix(1.0, 0.72 + 0.28*a*b, 0.35 + 0.65*rage);
}

// the raw plasma spitting out of an unstable crystal's blade, as Kylo Ren's does (in the blade's
// picture): along each edge, short jagged spikes of light jab out, each a narrow triangle leaning
// up, lasting a blink before another jabs out somewhere else; more, longer and faster in anger
vec3 rt_spikes(vec2 b, float rage){
  float L = uLength;
  float along = smoothstep(0.8, 2.0, b.y)*(1.0 - smoothstep(L - 2.5, L - 0.6, b.y));
  if (along <= 0.0) return vec3(0.0);
  float side = b.x > 0.0 ? 0.0 : 13.0;
  float d = max(abs(b.x) - 0.1, 0.0);
  if (d > 5.2) return vec3(0.0);
  vec3 acc = vec3(0.0);
  // two staggered rows of cells so spikes overlap
  for (int k = 0; k < 2; k++){
    float fk = float(k);
    float cell = 1.0;
    // each spike leans up: the further out, the higher it reaches
    float cy = (b.y - d*0.45)/cell + fk*0.5;
    float id = floor(cy), f = fract(cy);
    float tk = floor(uTime*(14.0 + 10.0*rage) + h11(id*3.1 + side + fk*7.0)*9.0);
    float seed = id*7.3 + tk*1.91 + side + fk*31.0;
    if (h11(seed) > 0.3 + 0.45*rage) continue;
    float reach = (0.7 + 3.4*h11(seed + 5.1))*(0.6 + 0.7*rage);
    float x = d/reach;
    if (x >= 1.0) continue;
    // a jagged triangle: wide at the blade, a point at its end, its sides kinked
    float half = 0.5*(1.0 - x)*(0.75 + 0.25*sin(x*17.0 + seed));
    float w = abs(f - 0.5 - 0.12*sin(x*9.0 + seed*2.0));
    float body = 1.0 - smoothstep(half*0.6, half, w);
    vec3 c = mix(vec3(1.0, 0.85, 0.8), RT_RED, smoothstep(0.0, 0.55, x));
    acc += c*body*(1.0 - x)*(1.6 + 0.8*rage);
  }
  return acc*along;
}

// the blade: Sol's glow from the file in crimson, its light seething up it and stuttering, its
// edges torn into tongues that spit and crackle, wider and wilder the angrier it is
vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float l = lvl(g);
  float rage = rt_rage();
  float lie = rt_lie();
  vec3 col = recol(g, RT_RED)*1.3;
  // the seething: dark and bright grain flowing up through the light
  float n = fbm3(vec2(b.x*2.6/max(r, 0.2) + 3.0, b.y*0.3 - uTime*1.6));
  col *= 0.7 + 0.6*n;
  if (part(0.0) > 0.5){
    // the torn edge: each side its own tongues, short and thick along the blade, flickering
    // fast; where one licks out the glow reaches further, between them it is bitten back
    float side = b.x > 0.0 ? 0.0 : 31.0;
    float edge = smoothstep(0.1, 0.8, abs(b.x)/max(r, 0.2));
    float t1 = vn(vec2(b.y*0.9 + side, uTime*(14.0 + 12.0*rage)));
    float t2 = vn(vec2(b.y*2.4 + side + 9.0, uTime*29.0));
    float tongue = smoothstep(0.45, 0.9, 0.65*t1 + 0.35*t2);
    col *= mix(1.0, 0.2 + (2.6 + 2.0*rage)*tongue, edge);
    // the crackle: tiny white-hot spits along the edge
    float spit = smoothstep(0.8, 0.96, vn(vec2(b.y*3.0 + side, uTime*45.0)));
    col += mix(RT_HOT, vec3(1.0, 0.9, 0.85), 0.4)*l*(0.7*tongue + 1.8*spit)*edge*(0.7 + 0.9*rage);
    col += rt_spikes(b, rage);
    col *= rt_stutter(rage);
  }
  col *= 1.0 + 0.25*rage + 0.5*lie;
  return col;
}
vec3 sig_core(vec3 c, vec2 b, float px){ return c*vec3(1.0, 0.55, 0.5)*(0.85 + 0.25*rt_rage() + 0.4*rt_lie()); }

// the black heart: as DOOM's, a black core up the blade's middle cracked with red fire, but
// never still: its edges ragged and crackling, the whole of it shaking with the blade's anger,
// its cracks flaring in each fit and blazing in the surge
vec4 sig_solid(vec4 o, vec2 b, float px){
  float L = uLength;
  if (part(1.0) < 0.5 || b.y < 0.5 || b.y > L*0.97) return o;
  float rage = rt_rage(), lie = rt_lie();
  float shake = (0.03 + 0.05*rage)*(vn(vec2(b.y*1.9, uTime*19.0)) - 0.5);
  float ragged = 0.05*(vn(vec2(b.y*5.0, uTime*12.0)) - 0.5) + 0.03*(vn(vec2(b.y*11.0, uTime*27.0)) - 0.5);
  float half = 0.15 + 0.05*vn(vec2(b.y*1.3 - uTime*0.6, 2.0)) + ragged;
  float cov = 1.0 - smoothstep(half - px, half + 0.035 + px, abs(b.x - shake));
  cov *= smoothstep(0.5, 1.4, b.y)*(1.0 - smoothstep(L*0.86, L*0.97, b.y))*rt_wake();
  if (cov <= 0.0) return o;
  float f1 = rxFlow(vec2(b.x*6.0 + 0.3, b.y*0.35 - uTime*0.5));
  float f2 = rxFlow(vec2(b.x*9.0 + 4.0, b.y*0.6 + uTime*0.4));
  float crack = max(1.0 - smoothstep(0.0, 0.05, abs(f1 - 0.5)), 0.7*(1.0 - smoothstep(0.0, 0.04, abs(f2 - 0.5))));
  float flick = 0.7 + 0.3*step(0.4, vn(vec2(b.y*0.7, uTime*17.0)));
  vec3 col = RT_BLACK + mix(RT_RED, RT_HOT, lie)*crack*(0.8 + 1.2*rage + 1.4*lie)*flick;
  return vec4(mix(o.rgb, col, cov*0.92), max(o.a, cov*0.92));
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

// the shroud's red glow and the sparks rising through it, the sparks the blade spits, the
// lightning and the surge's ring of force
vec3 sig_vol(vec3 ro, vec3 rd, float px){
  float L = uLength;
  vec3 fx = vec3(0.0);
  if (uFx <= 0.0 || fxNear(ro, rd, 0.0, L) > 16.0) return fx;
  float wake = rt_wake();
  float sw = clamp(uSwing, 0.0, 1.0), cl = clamp(uClash, 0.0, 1.0);
  float lie = rt_lie(), rage = rt_rage();
  if (part(2.0) > 0.5){
    fx += fxAura(ro, rd, 0.0, L, 4.5, RT_DEEP*1.6)*(0.8 + 0.4*rage + 0.8*lie);
    fx += fxMotes(ro, rd, px, 0.5, L, 0.6, 4.2, 32.0, 0.3, 13.0, RT_RED*1.4);
  }
  if (part(0.0) > 0.5){
    // the spitting: short sparks flung off the blade's edge, more of them in anger
    fx += fxSparks(ro, rd, px, L*0.1, L*0.95, 6.0 + 10.0*rage + 8.0*cl, 2.2 + 1.5*rage, 2.2 + 2.0*rage, 17.0, RT_EMBER*1.3);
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
