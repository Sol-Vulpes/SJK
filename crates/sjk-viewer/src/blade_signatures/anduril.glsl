// Anduril, the Flame of the West: a true sword of bright steel, flat and double-edged, with a
// fuller down it and the runes of its name cut along it in Tolkien's Cirth, glowing softly silver.
// It turns with its wearer's hand: broad from in front, thin seen edge on, the light sliding over
// its faces. Lit, it is Narsil reforged: seven broken shards of light hang in the air, draw
// together from the hilt up, each joint flashing, and cool to steel, and the runes kindle one
// after another behind them. A swing sends a flash up the runes, a clash sets them all blazing.
// Its hilt gains the sword's winged silver crossguard, which its wearer can take off.
// On the SJK hilt made for it (`sjk_hilts.rs`) the sword is a model, guard and all: this draws the
// runes and the light on the steel only (parts 6 and 7 off), for that steel is never broken.
// @part Glowing runes
// @part Winged crossguard
// @part Moonlit gleam
// @part Clash sparks
// @room 9
// @solid 1
// @solidnear 1
// @nearpull 1.2
// @moments own
// @trail starlight
// @palette {"corona.rim_cool":[0.35,0.5,0.75],"corona.rim_hot":[0.7,0.85,1.0],"corona.inner":[0.9,0.96,1.0],"core.white":[1.0,1.0,1.0],"core.fringe_cool":[0.45,0.6,0.85],"core.fringe_hot":[0.85,0.93,1.0],"light.color":[0.72,0.86,1.0],"trail":[0.75,0.88,1.0]}

const vec3 AN_RUNE = vec3(0.86, 0.94, 1.0);
const vec3 AN_MOON = vec3(0.50, 0.70, 1.0);
const vec3 AN_WHITE = vec3(0.95, 0.98, 1.0);

// ---- the reforging: lit, the blade is seven broken shards of light that draw together, from
// the hilt up, and are one blade a second and a half later
const float AN_SHARDS = 7.0;
float an_age(){ return uAge >= 2000.0 ? 1000.0 : uAge; }
// when shard k starts home, and how far home it is (0 broken, 1 joined)
float an_from(float k){ return 0.42 + 0.13*k; }
float an_join(float k){ float q = clamp((an_age() - an_from(k))/0.3, 0.0, 1.0); return q*q*(3.0 - 2.0*q); }
// how much of shard k is still light, not yet cooled
float an_hot(float k){ return 1.0 - smoothstep(an_from(k) + 0.2, an_from(k) + 0.75, an_age()); }
// the steel is a model: whole from the first
bool an_model(){ return part(7.0) < 0.5; }
bool an_whole(){ return an_model() || an_age() > 1.6; }
// the break between shard k-1 and shard k: its height on the axis and its slant
float an_cut(float k){ return k < 0.5 ? -0.3 : (k > AN_SHARDS - 0.5 ? uLength + 1.0 : uLength*(k + 0.34*(h11(k*7.7) - 0.5))/AN_SHARDS); }
float an_slant(float k){ return k < 0.5 || k > AN_SHARDS - 0.5 ? 0.0 : (mod(k, 2.0) < 0.5 ? 0.9 : -0.75); }
// where shard k hangs before it comes home, and how it is turned
vec3 an_off(float k){
  float a = 1.0 - an_join(k);
  return vec3((h11(k*3.1) - 0.5)*3.6, 0.5*k + 0.3*sin(uAge*5.0 + k*2.0), (h11(k*5.3) - 0.5)*3.0)*a*(k < 0.5 ? 0.25 : 1.0);
}
float an_turn(float k){ return (h11(k*9.1) - 0.5)*1.3*(1.0 - an_join(k)); }

// ---- the inscription, in Tolkien's Cirth: NANYE ANDURIL I NE NARSIL I MACIL ELENDILO, "I am
// Anduril who was Narsil, the sword of Elendil". Five runes to a number, four bits each.
float an_rune(float i){
  float row = floor(i/5.0), w = 0.0;
  if (row < 0.5) w = 74574.0;
  else if (row < 1.5) w = 153208.0;
  else if (row < 2.5) w = 649441.0;
  else if (row < 3.5) w = 319783.0;
  else if (row < 4.5) w = 690664.0;
  else if (row < 5.5) w = 963272.0;
  else if (row < 6.5) w = 648340.0;
  else if (row < 7.5) w = 362960.0;
  float j = i - row*5.0;
  float k = j < 0.5 ? 0.0000152587890625 : j < 1.5 ? 0.000244140625 : j < 2.5 ? 0.00390625 : j < 3.5 ? 0.0625 : 1.0;
  return mod(floor(w*k), 16.0);
}
// a point of the three by five lattice the runes are cut on
vec2 an_point(float c){ return vec2(mod(c, 3.0) - 1.0, floor(c/3.0)*0.5 - 1.0); }
// one stroke, its two ends packed in a byte
float an_stroke(vec2 p, float s){
  if (s < 0.5) return 9.0;
  vec2 a = an_point(floor(s/16.0)), b = an_point(mod(s, 16.0));
  vec2 k = vec2(0.24, 0.42);
  vec2 pa = p - a*k, ba = (b - a)*k;
  // a dot is a stroke with both ends in one place
  return length(pa - ba*clamp(dot(pa, ba)/max(dot(ba, ba), 1e-4), 0.0, 1.0)) - (floor(s/16.0) == mod(s, 16.0) ? 0.035 : 0.0);
}
// the distance (units) from p, in the rune's own cell, to rune g
float an_glyph(vec2 p, float g){
  vec3 s = vec3(0.0);
  if (g < 0.5) return 9.0;
  if (g < 1.5) s = vec3(53721.0, 56064.0, 0.0);
  else if (g < 2.5) s = vec3(49355.0, 45568.0, 0.0);
  else if (g < 3.5) s = vec3(53568.0, 16896.0, 0.0);
  else if (g < 4.5) s = vec3(49378.0, 38144.0, 0.0);
  else if (g < 5.5) s = vec3(49378.0, 49888.0, 0.0);
  else if (g < 6.5) s = vec3(55771.0, 37552.0, 0.0);
  else if (g < 7.5) s = vec3(49382.0, 25088.0, 0.0);
  else if (g < 8.5) s = vec3(53504.0, 0.0, 0.0);
  else if (g < 9.5) s = vec3(53683.0, 0.0, 0.0);
  else if (g < 10.5) s = vec3(51328.0, 0.0, 0.0);
  else if (g < 11.5) s = vec3(49355.0, 46693.0, 80.0);
  else if (g < 12.5) s = vec3(49382.0, 0.0, 0.0);
  else if (g < 13.5) s = vec3(53458.0, 0.0, 0.0);
  else if (g < 14.5) s = vec3(30464.0, 0.0, 0.0);
  float d = min(an_stroke(p, floor(s.x/256.0)), an_stroke(p, mod(s.x, 256.0)));
  d = min(d, min(an_stroke(p, floor(s.y/256.0)), an_stroke(p, mod(s.y, 256.0))));
  return min(d, an_stroke(p, s.z));
}
const float AN_COUNT = 39.0;
const float AN_FIRST = 3.4;
// the inscription at `b` (up: across the blade, along: from the hilt): how much of the pixel a
// stroke covers (x) and its light round it (y)
vec2 an_script(float up, float along, float px){
  float pitch = (uLength - 5.4 - AN_FIRST)/AN_COUNT;
  float u = (along - AN_FIRST)/pitch;
  float i = floor(u);
  float w = 0.055;
  float d = 9.0;
  if (i >= 0.0 && i < AN_COUNT && abs(up) < 0.9) d = an_glyph(vec2((u - i - 0.5)*pitch, up), an_rune(i));
  // the sun with its seven rays, by the hilt
  vec2 q = vec2(along - 2.1, up);
  float r = length(q);
  if (r < 0.9){
    float a = abs(mod(atan(q.y, q.x)/6.2832*7.0 + 7.5, 1.0) - 0.5)*6.2832/7.0*r;
    d = min(d, max(a - 0.1*(1.0 - (r - 0.26)/0.42), max(0.28 - r, r - 0.7)) + 0.03);
    d = min(d, abs(r - 0.13));
  }
  // far off a stroke is thinner than a pixel: it dims there, it never breaks up
  float cov = (1.0 - smoothstep(w - 0.5*px, w + 0.5*px + 0.012, d))*min(1.0, 2.4*w/max(px, 0.001));
  return vec2(cov, halo(max(d - w, 0.0), 0.16));
}
// how bright the runes are at height y: a soft glow that breathes, a flash running up them on a
// swing, all of them blazing on a clash, and a slow light climbing them now and then
float an_lit(float y){
  float L = uLength;
  float g = 0.85 + 0.12*sin(uClock*1.3 - y*0.16);
  if (uSince < 1.2){
    float at = uSince*L*2.6;
    g += 1.1*smoothstep(at - 16.0, at, y)*(1.0 - smoothstep(at, at + 1.5, y))*(1.0 - smoothstep(0.6, 1.2, uSince));
  }
  g += 0.3*clamp(uSwing, 0.0, 1.0) + 1.2*clamp(uClash, 0.0, 1.0);
  float q = rxMoment(16.0, 9.0, 3.0);
  if (q >= 0.0) g += 0.9*halo(abs(y - q*(L + 14.0) + 5.0), 4.5);
  // new forged, they kindle one after another behind the last shard
  float t = an_age() - (an_model() ? 0.15 : 1.6);
  float up = smoothstep(0.0, 1.0, t*34.0 - y + 1.0);
  return min(g, 2.1)*up + 1.1*up*(1.0 - smoothstep(0.0, 1.1, t - y/34.0));
}

// ---- the steel
const float AN_W0 = 1.02;
const float AN_W1 = 0.66;
const float AN_T = 0.34;
const float AN_TIP = 5.2;
float an_half(float y){ return min(mix(AN_W0, AN_W1, y/uLength), (uLength - y)*AN_W1*1.12/AN_TIP); }

// Where the ray meets shard k of the sword (the whole of it with k below 0): a flat diamond in
// section, its edges to either side (x), its faces to the front and back (z), drawn in to its
// point, all in flat planes, between the breaks above and below it. Cover, the place, the normal.
float an_blade(vec3 ro, vec3 rd, float k, float px, out vec3 p, out vec3 n, out float tn){
  float L = uLength, A = AN_W0/AN_T;
  tn = 0.0;
  float tf = 1e5;
  n = vec3(0.0, 0.0, 1.0);
  p = vec3(0.0);
  float k1 = (AN_W0 - AN_W1)/L, k2 = AN_W1*1.12/AN_TIP;
  for (int i = 0; i < 8; i++){
    float f = float(i);
    float sx = mod(f, 2.0) < 0.5 ? 1.0 : -1.0;
    float sz = mod(floor(f*0.5), 2.0) < 0.5 ? 1.0 : -1.0;
    float tip = f > 3.5 ? 1.0 : 0.0;
    vec3 m = vec3(sx, mix(k1, k2, tip), sz*A);
    float c = mix(AN_W0, L*k2, tip);
    float den = dot(m, rd), num = c - dot(m, ro);
    if (abs(den) < 1e-5){ if (num < 0.0) return 0.0; continue; }
    float t = num/den;
    if (den < 0.0){ if (t > tn){ tn = t; n = m; } } else tf = min(tf, t);
  }
  float lo = k < -0.5 ? 0.0 : k, hi = k < -0.5 ? AN_SHARDS : k + 1.0;
  for (int i = 0; i < 2; i++){
    float s = i == 0 ? -1.0 : 1.0;
    float at = i == 0 ? lo : hi;
    vec3 m = vec3(an_slant(at), 1.0, 0.0)*s;
    float den = dot(m, rd), num = an_cut(at)*s - dot(m, ro);
    if (abs(den) < 1e-5){ if (num < 0.0) return 0.0; continue; }
    float t = num/den;
    if (den < 0.0){ if (t > tn){ tn = t; n = m; } } else tf = min(tf, t);
  }
  p = ro + rd*tn;
  n = normalize(n);
  float soft = 0.01 + 0.7*px;
  return smoothstep(-0.2*soft, soft, tf - tn);
}

// polished steel's light: a made-up sky over a dark ground, a key light and a cool second one
vec3 an_sky(vec3 r, float rough){
  float h = r.x*0.62 + r.y*0.42 + r.z*0.34;
  vec3 c = mix(vec3(0.25, 0.28, 0.33), vec3(0.74, 0.79, 0.86), smoothstep(-0.65, 0.75, h));
  c += vec3(0.42, 0.43, 0.44)*halo(abs(h - 0.52), 0.13 + rough);
  c += vec3(0.16, 0.20, 0.28)*halo(abs(h + 0.38), 0.10 + rough);
  // the game brightens what it draws: steel this dark here is bright steel there
  return c*c*0.95;
}
vec3 an_steel(vec3 p, vec3 n, vec3 rd, float px){
  float w = max(an_half(p.y), 0.05), u = p.x/w;
  float side = n.z >= 0.0 ? 1.0 : -1.0;
  // the fuller: a hollow down the middle of both faces, running out before the point
  float g = 0.52*(1.0 - smoothstep(uLength*0.86, uLength*0.93, p.y));
  float inside = 1.0 - smoothstep(g - 0.05 - px, g, abs(p.x));
  float broken = 1.0 - step(0.5, abs(n.y));
  vec3 m = n;
  m.x = mix(m.x, -0.42*p.x/max(g, 0.01), inside*broken);
  // hammered and polished by hand: the faces are never quite flat
  m.x += 0.02*sin(p.y*0.55 + 1.3*side) + 0.012*sin(p.y*1.37 + p.x*2.0);
  m.y += 0.014*sin(p.y*0.31 + 2.0);
  vec3 r = reflect(rd, normalize(m));
  vec3 c = an_sky(r, 0.05);
  float grain = vn(vec2(p.x*26.0 + side*7.0, p.y*1.1));
  c *= 1.0 + 0.16*(grain - 0.5)*(1.0 - smoothstep(0.02, 0.09, px));
  // the fuller's shoulder, and the honed edge
  c *= 1.0 - 0.35*halo(abs(abs(p.x) - g), 0.05 + px)*step(0.05, g);
  c = mix(c, c*0.82, inside);
  c += vec3(0.20, 0.22, 0.26)*smoothstep(0.86, 0.97, abs(u))*broken;
  // seen edge on it is a bright line, never a dark one
  c += vec3(0.12, 0.14, 0.17)*(1.0 - smoothstep(0.05, 0.5, abs(rd.z)));
  if (part(2.0) > 0.5){
    // moonlight running down the edge now and then
    float at = mod(uClock*9.0, uLength*2.6);
    c += AN_WHITE*halo(abs(p.y - at + abs(p.x)*1.5), 1.6)*0.22;
  }
  return c;
}

// The runes and the light on a blade that is a model: the dark of the cuts laid on its steel, then
// what shines over it, as one layer.
vec4 an_light(vec3 ro, vec3 rd, float px){
  vec3 p, n;
  float tn;
  float a = an_blade(ro, rd, -1.0, px, p, n, tn);
  if (a <= 0.0) return vec4(0.0);
  vec4 o = vec4(0.0);
  if (part(0.0) > 0.5){
    vec3 f = abs(rd.z) > 0.05 ? ro - rd*ro.z/rd.z : p;
    vec2 s = an_script(n.z >= 0.0 ? -f.x : f.x, f.y, px/max(abs(rd.z), 0.12))*smoothstep(0.1, 0.4, abs(rd.z));
    float lit = an_lit(p.y);
    float cut = 0.62*max(s.x, s.y*0.8), ink = s.x*clamp(0.6 + 0.5*lit, 0.0, 1.0);
    vec3 shine = mix(AN_RUNE, vec3(1.0), clamp(lit - 0.6, 0.0, 1.0))*(0.72 + 0.4*lit);
    o = vec4(shine*ink + AN_MOON*s.y*0.12*lit*(1.0 - ink), 1.0 - (1.0 - cut)*(1.0 - ink));
  }
  float gleam = 0.3*clamp(uClash, 0.0, 1.0);
  if (part(2.0) > 0.5){
    float at = mod(uClock*9.0, uLength*2.6);
    gleam += 0.22*halo(abs(p.y - at + abs(p.x)*1.5), 1.6);
  }
  gleam = clamp(gleam, 0.0, 1.0)*(1.0 - o.a);
  o = vec4(o.rgb + AN_WHITE*gleam, o.a + gleam);
  return vec4(o.rgb/max(o.a, 0.001), o.a*a);
}

// the sword at the ray, whole or in shards, with its runes
vec4 an_sword(vec3 ro, vec3 rd, float px){
  vec3 p, n;
  float tn;
  if (an_whole()){
    if (an_model()) return an_light(ro, rd, px);
    float a = an_blade(ro, rd, -1.0, px, p, n, tn);
    if (a <= 0.0) return vec4(0.0);
    vec3 c = an_steel(p, n, rd, px);
    if (part(0.0) > 0.5){
      // read on the blade's middle plane, so no rune breaks over the ridge
      vec3 f = abs(rd.z) > 0.05 ? ro - rd*ro.z/rd.z : p;
      vec2 s = an_script(n.z >= 0.0 ? -f.x : f.x, f.y, px/max(abs(rd.z), 0.12))*smoothstep(0.1, 0.4, abs(rd.z));
      float lit = an_lit(p.y);
      // cut dark into the steel, light standing in the cut
      c *= 1.0 - 0.62*max(s.x, s.y*0.8);
      c += AN_MOON*s.y*0.12*lit;
      c = mix(c, mix(AN_RUNE, vec3(1.0), clamp(lit - 0.6, 0.0, 1.0))*(0.72 + 0.4*lit), s.x*clamp(0.6 + 0.5*lit, 0.0, 1.0));
    }
    c += AN_RUNE*0.35*clamp(uClash, 0.0, 1.0);
    return vec4(c, a);
  }
  vec4 best = vec4(0.0);
  float near = 1e6;
  for (int i = 0; i < 7; i++){
    float k = float(i);
    vec3 mid = vec3(0.0, 0.5*(max(an_cut(k), 0.0) + min(an_cut(k + 1.0), uLength)), 0.0);
    mat2 r1 = rot(an_turn(k)), r2 = rot(an_turn(k + 20.0));
    vec3 o = ro - mid - an_off(k), d = rd;
    o = vec3(r1*o.xy, o.z); d = vec3(r1*d.xy, d.z);
    vec2 oz = r2*o.xz, dz = r2*d.xz;
    o = vec3(oz.x, o.y, oz.y) + mid; d = vec3(dz.x, d.y, dz.y);
    float a = an_blade(o, d, k, px, p, n, tn);
    if (a <= 0.0 || (tn > near && best.a > 0.5)) continue;
    near = tn;
    float hot = an_hot(k);
    vec3 c = mix(an_steel(p, n, d, px), mix(AN_RUNE, vec3(1.0), 0.45 + 0.4*abs(n.z)), hot*0.88);
    best = vec4(mix(best.rgb, c, a), max(best.a, a));
  }
  return best;
}

// ---- the crossguard: two arms sweeping up toward the blade, each ending in a wing, round a small block at the emitter
vec4 an_bar(vec3 ro, vec3 rd, vec3 a, vec3 b, float r0, float r1, float flare, float px, out vec3 at, out float s){
  float d = raySegRaw(ro, rd, a, b, s);
  float r = mix(r0, r1, smoothstep(0.0, 0.55, s)) + flare*smoothstep(0.72, 1.0, s);
  at = vec3(0.0);
  if (d > r + px) return vec4(0.0);
  vec3 q = a + (b - a)*s;
  float t = dot(q - ro, rd);
  vec3 o = ro + rd*t - q;
  vec3 n = normalize(o - rd*sqrt(max(r*r - d*d, 0.0)));
  at = q + n*r;
  vec3 c = an_sky(reflect(rd, n), 0.1)*0.95;
  return vec4(c, clamp((r - d)/max(px, 0.001) + 0.5, 0.0, 1.0));
}
// The wing an arm ends in, flat: narrow where it leaves the arm, fanning out to two horns with a
// hollow curve between them, a dark eye set in it. `e` which side (-1 or 1).
vec4 an_wing(vec3 ro, vec3 rd, float e, float px){
  if (abs(rd.z) < 0.02) return vec4(0.0);
  float side = rd.z < 0.0 ? 1.0 : -1.0;
  float t = (0.14*side - ro.z)/rd.z;
  vec3 p = ro + rd*t;
  // along the arm, and across it
  vec2 ax = normalize(vec2(3.9, 1.25));
  vec2 q = vec2(p.x*e, p.y) - vec2(4.15, 1.12);
  vec2 l = vec2(dot(q, ax), dot(q, vec2(-ax.y, ax.x)));
  if (l.x < -1.3 || l.x > 1.2 || abs(l.y) > 1.4) return vec4(0.0);
  float f = clamp((l.x + 1.2)/1.75, 0.0, 1.0);
  float w = 0.22 + 0.86*f*f*f;
  float v = l.y/max(w, 0.05);
  float out_ = 0.42 + 0.38*v*v;
  float d = max(abs(l.y) - w, l.x - out_);
  float a = clamp(0.5 - d/max(px, 0.02), 0.0, 1.0);
  vec3 n = normalize(vec3((ax*0.18 + vec2(-ax.y, ax.x)*v*0.75)*vec2(e, 1.0), side));
  vec3 c = an_sky(reflect(rd, n), 0.1) + vec3(0.2)*smoothstep(-0.13, -0.03, d);
  float eye = length((l - vec2(-0.06, 0.0))/vec2(0.32, 0.26));
  c = mix(c, vec3(0.025, 0.03, 0.045), 1.0 - smoothstep(0.85, 1.0 + px, eye));
  return vec4(c, a);
}
vec4 an_guard(vec3 ro, vec3 rd, float px){
  vec4 o = vec4(0.0);
  float s;
  vec3 at;
  for (int i = 0; i < 2; i++){
    float e = i == 0 ? -1.0 : 1.0;
    vec4 c = an_bar(ro, rd, vec3(0.5*e, -0.1, 0.0), vec3(3.55*e, 0.93, 0.0), 0.52, 0.27, 0.0, px, at, s);
    vec4 w = an_wing(ro, rd, e, px);
    c = vec4(mix(c.rgb, w.rgb, w.a), max(c.a, w.a));
    o = vec4(mix(o.rgb, c.rgb, c.a), max(o.a, c.a));
  }
  vec4 b = an_bar(ro, rd, vec3(-0.5, -0.12, 0.0), vec3(0.5, -0.12, 0.0), 0.68, 0.68, 0.0, px, at, s);
  return vec4(mix(o.rgb, b.rgb, b.a), max(o.a, b.a));
}

// ---- what the blade's light does round it
vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float L = uLength;
  float d = rxOut(b, L - 0.6, 0.35);
  float cl = clamp(uClash, 0.0, 1.0), sw = clamp(uSwing, 0.0, 1.0);
  vec3 c = AN_MOON*(halo(d, 0.8)*0.08 + halo(d, 2.6)*0.045)*(1.0 + 0.8*sw + 1.8*cl);
  if (part(0.0) > 0.5) c += AN_MOON*halo(d, 1.7)*0.045*an_lit(clamp(b.y, 0.0, L));
  // while it grows it is only light, a thin line for the shards to gather on
  float grow = an_model() ? 0.0 : 1.0 - smoothstep(0.08, 0.4, an_age());
  c += AN_WHITE*(halo(abs(b.x), 0.16)*0.9 + halo(abs(b.x), 0.9)*0.25)*grow*smoothstep(-0.4, 0.4, b.y);
  return c*tipFadeB(b)*roomFade(abs(b.x));
}
vec3 sig_core(vec3 c, vec2 b, float px){ return an_model() ? vec3(0.0) : c*(1.0 - smoothstep(0.05, 0.3, an_age())); }

vec4 sig_vol_solid(vec3 ro, vec3 rd, float px){
  vec4 o = an_sword(ro, rd, px);
  if (part(1.0) > 0.5 && part(6.0) > 0.5){
    vec4 g = an_guard(ro, rd, px);
    g.a *= rxLife(0.05, 0.35, 0.2);
    o = vec4(mix(o.rgb, g.rgb, g.a), max(o.a, g.a));
  }
  o.a *= uAge >= 2000.0 ? rxLife(0.0, 0.1, 0.3) : 1.0;
  return o;
}

vec3 sig_vol(vec3 ro, vec3 rd, float px){
  vec3 fx = vec3(0.0);
  float L = uLength, s;
  if (fxNear(ro, rd, 0.0, L) > 9.0) return fx;
  if (!an_whole()){
    // the shards' own light, and the flash as each comes home
    for (int i = 0; i < 7; i++){
      float k = float(i);
      vec3 mid = vec3(0.0, 0.5*(max(an_cut(k), 0.0) + min(an_cut(k + 1.0), L)), 0.0) + an_off(k);
      vec3 up = vec3(0.0, L*0.5/AN_SHARDS, 0.0);
      float a = an_turn(k);
      up = vec3(-up.y*sin(a), up.y*cos(a), 0.0);
      float d = raySegRaw(ro, rd, mid - up, mid + up, s);
      fx += (AN_WHITE*halo(d, 0.8)*0.5 + AN_MOON*halo(d, 2.0)*0.32)*an_hot(k);
      float q = (an_age() - an_from(k) - 0.24)/0.34;
      if (q > 0.0 && q < 1.0) fx += fxFlare(ro, rd, vec3(0.0, max(an_cut(k), 0.0), 0.0), px, 0.22, 3.4, 4.0, 0.0, AN_MOON)*(1.0 - q)*(1.0 - q)*1.3;
    }
  }
  float cl = clamp(uClash, 0.0, 1.0);
  if (part(3.0) > 0.5 && cl > 0.01){
    fx += rxSparkShower(ro, rd, px, vec3(0.0, L*0.55, 0.0), 1.0 - cl, 18.0, 5.0, floor(uClock - uClashT), AN_WHITE, AN_MOON);
    fx += fxFlare(ro, rd, vec3(0.0, L*0.55, 0.0), px, 0.3, 4.5, 4.0, 0.0, AN_MOON)*cl*cl;
  }
  return fx;
}
