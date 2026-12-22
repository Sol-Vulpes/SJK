// Anduril as a lightsaber: the same sword drawn in light. A straight silver-white blade of plasma
// with a sword's outline and point, its edges bright, its middle a pale moonlit blue in which the
// runes of its name burn white. Lit, seven broken shards of light draw together from the hilt up.
// A swing sends a flash up the runes, a clash sets them all blazing.
// @part Glowing runes
// @part Clash sparks
// @room 9
// @solid 1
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
bool an_whole(){ return an_age() > 1.6; }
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
  float t = an_age() - 1.6;
  float up = smoothstep(0.0, 1.0, t*34.0 - y + 1.0);
  return min(g, 2.1)*up + 1.1*up*(1.0 - smoothstep(0.0, 1.1, t - y/34.0));
}

float an_half(float y){ return min(mix(1.0, 0.7, y/uLength), 0.7*sqrt(max(uLength - y, 0.0)/4.5)); }
// the shard at b: x its number, y the place moved home, z across
vec3 an_home(vec2 b){
  vec3 best = vec3(-1.0, b.x, b.y);
  for (int i = 0; i < 7; i++){
    float k = float(i);
    float m = 0.5*(max(an_cut(k), 0.0) + min(an_cut(k + 1.0), uLength));
    vec2 q = rot(an_turn(k))*(b - vec2(0.0, m) - an_off(k).xy) + vec2(0.0, m);
    if (q.y > an_cut(k) - an_slant(k)*q.x && q.y < an_cut(k + 1.0) - an_slant(k + 1.0)*q.x && abs(q.x) < an_half(q.y)) best = vec3(k, q);
  }
  return best;
}
vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float L = uLength;
  float y = clamp(b.y, 0.0, L);
  float d = length(vec2(max(abs(b.x) - an_half(y), 0.0), b.y - y));
  float cl = clamp(uClash, 0.0, 1.0), sw = clamp(uSwing, 0.0, 1.0);
  float in_ = an_whole() ? 1.0 : smoothstep(0.5, 1.6, an_age());
  vec3 c = (AN_WHITE*halo(d, 0.22)*0.25 + AN_MOON*(halo(d, 0.9)*0.3 + halo(d, 2.8)*0.13))*(1.0 + 0.4*sw + 1.2*cl)*in_;
  float grow = 1.0 - smoothstep(0.08, 0.4, an_age());
  c += AN_WHITE*(halo(abs(b.x), 0.16)*0.9 + halo(abs(b.x), 0.9)*0.25)*grow*smoothstep(-0.4, 0.4, b.y);
  return c*tipFadeB(b)*roomFade(abs(b.x));
}
vec3 sig_core(vec3 c, vec2 b, float px){ return c*(1.0 - smoothstep(0.05, 0.3, an_age())); }
vec4 sig_solid(vec4 o, vec2 b, float px){
  vec3 h = an_whole() ? vec3(0.0, b) : an_home(b);
  if (h.x < -0.5 || h.z < -0.3 || h.z > uLength) return o;
  float w = an_half(h.z), x = abs(h.y);
  float a = 1.0 - smoothstep(w - 0.03 - px, w + 0.02 + 0.5*px, x);
  if (a <= 0.0) return o;
  float u = x/max(w, 0.05);
  vec3 c = mix(vec3(0.05, 0.11, 0.30), AN_WHITE*0.8, smoothstep(0.45, 0.86, u));
  c *= 0.9 + 0.1*sin(h.z*0.5 - uClock*2.0);
  if (part(0.0) > 0.5 && an_whole()){
    vec2 s = an_script(-h.y, h.z, px);
    float lit = an_lit(h.z);
    c += AN_MOON*s.y*0.12*lit;
    c = mix(c, vec3(1.0), s.x*clamp(0.6 + 0.4*lit, 0.0, 1.0));
  }
  if (!an_whole()) c = mix(c, vec3(1.0), 0.6*an_hot(h.x));
  c += 0.4*clamp(uClash, 0.0, 1.0);
  return vec4(mix(o.rgb, c, a), max(o.a, a));
}
vec3 sig_vol(vec3 ro, vec3 rd, float px){
  vec3 fx = vec3(0.0);
  float L = uLength;
  if (fxNear(ro, rd, 0.0, L) > 9.0) return fx;
  float cl = clamp(uClash, 0.0, 1.0);
  if (part(1.0) > 0.5 && cl > 0.01){
    fx += rxSparkShower(ro, rd, px, vec3(0.0, L*0.55, 0.0), 1.0 - cl, 18.0, 5.0, floor(uClock - uClashT), AN_WHITE, AN_MOON);
    fx += fxFlare(ro, rd, vec3(0.0, L*0.55, 0.0), px, 0.3, 4.5, 4.0, 0.0, AN_MOON)*cl*cl;
  }
  return fx;
}
