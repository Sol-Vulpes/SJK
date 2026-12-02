// Sun: Sol's own blade, blade 001, a star held in the hand. A white-gold core under an orange
// corona that breathes slowly, calm and huge where the Starforge is busy: dark sunspots drift
// along the core, more prominences than any of Sol's blades arch off it, a solar wind of pale motes
// rides out to the tip, and the widest warm glow of any blade. Coronal rain: faint magnetic
// loops stand off the blade, and plasma cooling at their tops slides back down them to the
// blade in glowing beads, as on the real Sun. It lights as a sunrise, deep red at first and
// warming to white gold as it grows, with a dawn flare at the emitter once it is out; it goes
// out as a sunset, cooling to deep red as it slides back in. A swing makes the corona swell
// and the wind blow harder; a clash is a total eclipse's diamond ring: a dark moon covers the
// blade where it lands, the corona shows as a ring round it and, as the moon slides off, one
// blinding point flares on the ring's edge.
// @part Sunspots and corona
// @arcs Prominences
// @motes Sparks
// @star Glint
// @haze Haze
// @room 10
// @signatureroom 16
// @solid 1
// @moments own
// @palette {"corona.rim_cool":[1.0,0.2,0.02],"corona.rim_hot":[1.0,0.42,0.05],"corona.inner":[1.0,0.72,0.24],"core.white":[1.0,0.97,0.86],"core.fringe_cool":[1.0,0.42,0.05],"core.fringe_hot":[1.0,0.72,0.24],"light.color":[1.5,0.85,0.3],"trail":[1.0,0.6,0.12]}
// @trail plasma
// @extras {"card":"sjk_alpha_000","card_name":"SJK Alpha 000 (Sol)","finish":"solar"}
// @extra {"id":"flare_trail","name":"Flare trail","trail":"flare"}
// @extra {"id":"swing_embers","name":"Embers","layer":4,"sheds":{"kind":"ember","per_unit":0.3,"life":1.6,"size":0.9,"fall":0.0,"rise":40.0,"drift":16.0,"fling":0.25,"moving":0.06}}
// @extra {"id":"heat_wake","name":"Heat wake","blaze":true}
// @extra {"id":"solar_flare","name":"Solar flare","layer":1}
// @extra {"id":"plasma_helix","name":"Plasma helix","layer":2}
// @extra {"id":"worlds","name":"Orbiting worlds","layer":3}
//
// Sol's Sun blade's own layers (Sol, 02/12/2026: "more effect, look cooler"), each an extra drawn
// only while its wearer has it on (`blade_extras.rs`), never on the Sun blade itself:
// - Solar flare (layer 1): every 14 seconds the star erupts. A great prominence tears up off the
//   blade and climbs far out of it, white hot along its spine, a blinding flash at its feet, a
//   ring of light bursting out round the blade and a shower of sparks flung off the loop's top as
//   it snaps; the whole blade flares white gold with it.
// - Plasma helix (layer 2): two twisted ropes of plasma wound round the blade, light racing up
//   them, white gold where they are hottest and cooling to orange at their edges.
// - Embers (the Swing embers extra, layer 4, 02/12/2026, Sol: "a lot of embers flying around",
//   then "more abundant, not as packed", as round an embered knight in Dark Souls 3): its swings
//   shed three times the embers they did, longer lived and flung further, it sheds them as its
//   wearer moves too, and embers drift up round the blade all the time in five loose layers out
//   to six units from it and nine above its tip, each a flake tumbling and swaying as it rises,
//   cooling from yellow white to deep red; now and then one leaves the blade's edge itself.
// - Orbiting worlds (layer 3): three small worlds wheeling round the star on tilted orbits, a red
//   rock, a blue-green world and a banded gold giant, each lit on the side facing the blade and
//   dark on the other.


const vec3 SU_WHITE = vec3(1.0, 0.96, 0.84);
const vec3 SU_GOLD = vec3(1.0, 0.7, 0.26);
const vec3 SU_ORANGE = vec3(1.0, 0.42, 0.06);
const vec3 SU_RED = vec3(1.0, 0.16, 0.03);

// the slow breath of the whole star (about five seconds), 0 to 1
float su_breath(){ return 0.5 + 0.5*sin(uTime*1.25 + uSeed*6.2832); }
// how far the sunrise has warmed (0 deep red, 1 white gold) and the sunset cooled (1 deep red)
float su_dawn(){ return uAge >= 2000.0 ? 1.0 : smoothstep(0.0, 0.9, uAge); }
float su_dusk(){ return uAge >= 2000.0 ? smoothstep(0.0, 0.3, uAge - 2000.0) : 0.0; }
// a colour seen at sunrise or sunset: its level kept, its hue a red sun low on the horizon
vec3 su_sky(vec3 c){
  vec3 low = lvl(c)*mix(SU_RED, SU_ORANGE, 0.35);
  float red = max(1.0 - su_dawn(), su_dusk());
  return mix(c, low, red*0.85);
}
// sunspots at height y: dark umbrae drifting slowly along the blade, 0 to 1
float su_spot(float y){
  float n = vn(vec2(y*0.3 - uTime*0.11, uSeed*7.0 + 3.0));
  float n2 = vn(vec2(y*0.55 + uTime*0.07, uSeed*3.0 + 11.0));
  float spot = max(smoothstep(0.7, 0.86, n), smoothstep(0.76, 0.9, n2)*0.8)*part(0.0);
  return spot*smoothstep(1.5, 4.0, y)*(1.0 - smoothstep(uLength - 3.0, uLength, y));
}
// the solar flare (layer 1): how far through the eruption it is (0 to 1), -1 between them
float su_flareQ(){ return rxMoment(14.0, 0.0, 3.6); }
// its eruption's number, which chooses where round the blade it tears out
float su_flareK(){ return floor((uClock + uSeed*7.0)/14.0); }
// how much the blade flares with it: at once as it erupts, dying away
float su_flare_glow(){
  float q = su_flareQ();
  return q < 0.0 ? 0.0 : smoothstep(0.0, 0.04, q)*(1.0 - smoothstep(0.08, 0.6, q));
}

// where a clash lands on the blade
float su_clash_y(){ return uLength*0.62; }

vec3 sig_glow(vec3 g, vec2 b, float r, float px){
  float br = su_breath();
  float top = uLength*uIgn;
  float cl = clamp(uClash, 0.0, 1.0);
  // the corona breathes and swells with a swing; a clash lights the place it lands
  vec3 o = g*(0.92 + 0.16*br + 0.3*uSwing);
  // the sunspots darken the glow next to the core too, so they show from afar
  o = mix(o, o*vec3(1.0, 0.45, 0.15)*0.6, su_spot(b.y)*0.7*exp(-pow(b.x/max(r*0.8, px), 2.0)));
  // under the moon of the diamond ring the blade goes dark
  float under = 1.0 - smoothstep(SU_MOON*0.9, SU_MOON*1.02, length(b - su_moon_at()));
  o *= 1.0 - 0.97*under*su_moon();
  // the rising sun: a white-hot edge climbing the blade while it grows
  float rising = 1.0 - smoothstep(0.7, 1.0, uIgn);
  o += SU_WHITE*lvl(g)*1.6*exp(-pow((b.y - top)/2.2, 2.0))*rising;
  // the solar flare: the whole star flares white gold as it erupts
  o += SU_WHITE*lvl(g)*0.9*su_flare_glow()*part(1.0);
  return su_sky(o);
}

vec3 sig_core(vec3 c, vec2 b, float px){
  // sunspots: the core runs deep orange where they drift past
  vec3 o = mix(c, c*vec3(1.0, 0.42, 0.12)*0.7, su_spot(b.y)*0.85);
  o *= 0.95 + 0.1*su_breath();
  float under = 1.0 - smoothstep(SU_MOON*0.9, SU_MOON*1.02, length(b - su_moon_at()));
  o *= 1.0 - 0.97*under*su_moon();
  return su_sky(o);
}

// coronal rain: loop k (0 to 2) of magnetic field standing off the blade, each living about
// seven seconds and reborn elsewhere; plasma beads slide down it from its top to both feet,
// faster as they fall, glowing gold and cooling to red as they near the blade
vec3 su_rain(vec3 ro, vec3 rd, float px, float k){
  float s, ta;
  vec3 col = vec3(0.0);
  float per = 6.5 + 1.5*h11(k*3.7);
  float cyc = uTime/per + h11(k*5.1 + uSeed);
  float n = floor(cyc), q = fract(cyc);
  float life = smoothstep(0.0, 0.15, q)*(1.0 - smoothstep(0.8, 1.0, q));
  float span = 4.0 + 3.0*h11(n*2.3 + k);
  float y0 = uLength*(0.12 + 0.62*h11(n*1.7 + k*4.1));
  float H = 2.6 + 1.8*h11(n*3.1 + k);
  // its own way round the blade, so from any side some loops show their arch
  float side = h11(n*4.9 + k*2.2);
  // skipped between lives and where the ray passes far from it: the arch and its beads lie within
  // H/2 of the line halfway up it, and their widest halo is nothing past three widths
  if (life <= 0.0) return col;
  float far = raySegRaw(ro, rd, around(0.35 + 0.5*H, side, y0), around(0.35 + 0.5*H, side, y0 + span), s);
  if (far > 0.5*H + 3.0*max(0.6, px)) return col;
  // the loop itself: a faint arch, brightest at its top
  float best = 1e3, bs = 0.0;
  vec3 prev = around(0.35, side, y0);
  for (int j = 1; j <= 10; j++){
    float f = float(j)/10.0;
    vec3 p = around(0.35 + H*sin(3.1416*f), side, y0 + span*f);
    float d = raySeg(ro, rd, prev, p, s);
    if (d < best){ best = d; bs = (float(j) - 1.0 + s)/10.0; }
    prev = p;
  }
  float top = sin(3.1416*bs);
  col += (SU_ORANGE*halo(best, max(0.08, px))*0.55 + SU_RED*halo(best, 0.6)*0.2)*(0.4 + 0.6*top);
  // the beads: each starts at the top and falls to one foot, accelerating
  for (int i = 0; i < 6; i++){
    float fi = float(i);
    float g = fract(uTime*(0.22 + 0.08*h11(fi*1.9 + k)) + h11(fi*6.7 + k*3.3));
    float fall = g*g;
    float f = 0.5 + (h11(fi*2.9 + k) < 0.5 ? -0.5 : 0.5)*fall;
    vec3 p = around(0.35 + H*sin(3.1416*f), side, y0 + span*f);
    float d = rayPt(ro, rd, p, ta);
    float bead = smoothstep(0.0, 0.1, g)*(1.0 - smoothstep(0.85, 1.0, g));
    vec3 c = mix(SU_GOLD, SU_RED, smoothstep(0.2, 1.0, fall));
    col += (mix(SU_WHITE, c, 0.5)*halo(d, max(0.09, px))*1.6 + c*halo(d, 0.4)*0.35)*bead;
  }
  return col*life;
}

// the diamond ring's moon: radius in units, and how much of it covers the blade (0 to 1)
const float SU_MOON = 2.4;
float su_moon(){
  float a = 1.0 - clamp(uClash, 0.0, 1.0);
  return uClash > 0.01 ? smoothstep(0.0, 0.06, a)*(1.0 - smoothstep(0.35, 0.75, a)) : 0.0;
}
// where the moon's disc is in the blade's picture: it slides up the blade over the clash
vec2 su_moon_at(){
  float a = 1.0 - clamp(uClash, 0.0, 1.0);
  return vec2(0.0, su_clash_y() - 0.6 + 1.6*a);
}

vec3 sig_vol(vec3 ro, vec3 rd, float px){
  float L = uLength, br = su_breath();
  float sw = clamp(uSwing, 0.0, 1.0), cl = clamp(uClash, 0.0, 1.0);
  float y0 = L*0.12, y1 = L*0.96;
  vec3 col = vec3(0.0);
  float corona = part(0.0)*uFx;

  // the widest warm glow of any blade, breathing with the star
  col += fxAura(ro, rd, y0, y1, 4.6 + 0.6*br + 1.2*sw, SU_ORANGE)*(0.7 + 0.25*br)*corona;
  // the solar wind: pale motes riding out along the blade to the tip
  col += fxMotes(ro, rd, px, y0, y1 + 1.0, 0.9, 4.2, 16.0, 0.07 + 0.05*sw, 1.9, mix(SU_GOLD, SU_WHITE, 0.4))*(0.8 + 0.6*sw)*corona;

  // the dawn: once the blade is out, a flare at the emitter and a warm bloom up the blade
  float dawn = smoothstep(0.25, 0.45, uAge)*(1.0 - smoothstep(0.6, 1.8, uAge))*step(uAge, 1000.0);
  if (dawn > 0.001){
    col += fxFlare(ro, rd, vec3(0.0, 1.2, 0.0), px, 0.45, 9.0, 4.0, 0.4, SU_GOLD)*dawn*1.4;
    col += fxAura(ro, rd, 0.0, L, 2.0 + 6.0*smoothstep(0.25, 1.4, uAge), mix(SU_WHITE, SU_GOLD, 0.5))*dawn*0.8;
  }

  // coronal rain on three loops (none drawn with the part off)
  if (corona > 0.0){
    for (int k = 0; k < 3; k++){
      col += su_rain(ro, rd, px, float(k))*corona;
    }
  }

  // Sol's Sun blade's layers (off on the Sun blade itself)
  if (uFx > 0.0 && part(1.0) > 0.5){
    col += su_eruption(ro, rd, px)*uFx;
  }
  if (uFx > 0.0 && part(4.0) > 0.5){
    // embers drifting up round the blade in loose layers, as embers rise round an embered
    // knight: abundant, spread wide, each a flake tumbling as it rises; more on a swing
    float em = (1.0 + 0.4*sw)*uFx;
    float top = L + 9.0;
    // the layers spread over the room the blade's quad keeps round it (`uReach`), short of
    // where it fades out
    float RR = 0.7*uReach;
    col += su_ember_shell(ro, rd, px, 0.22*RR + 0.8, -1.0, top, 2.0, 0.7, 1.0)*em;
    col += su_ember_shell(ro, rd, px, 0.42*RR + 0.6, -1.0, top, 2.3, 0.62, 2.0)*em;
    col += su_ember_shell(ro, rd, px, 0.6*RR + 0.4, -1.0, top, 2.6, 0.55, 3.0)*em;
    col += su_ember_shell(ro, rd, px, 0.78*RR + 0.2, -1.0, top, 2.9, 0.5, 4.0)*em;
    col += su_ember_shell(ro, rd, px, 0.95*RR, -1.0, top, 3.2, 0.45, 5.0)*em;
    // and now and then one leaves the blade's edge itself, white hot
    col += rxBorn(ro, rd, px, 10.0 + 8.0*sw, y0, y1, 0.45 + 0.4*sw, 3.5, 7.0, 0.1, 3.0, SU_WHITE*1.6, SU_ORANGE*1.3)*em;
  }
  if (uFx > 0.0 && part(2.0) > 0.5){
    float ph = uTime*0.06;
    col += rxRibbon(ro, rd, 0.9, 1.3, 1.4, ph, y0, y1, 0.42, 3.0, mix(SU_WHITE, SU_GOLD, 0.3)*1.6, SU_ORANGE*1.2)*uFx;
    col += rxRibbon(ro, rd, 0.9, 1.3, 1.4, ph + 0.5, y0, y1, 0.42, 7.0, mix(SU_WHITE, SU_GOLD, 0.3)*1.6, SU_ORANGE*1.2)*uFx;
    // light racing up the ropes
    col += gxHelix(ro, rd, px, 8.0, 1.1, 1.4, 0.22, 5.0, SU_WHITE*1.4, SU_GOLD)*uFx;
  }
  // the clash: a total eclipse's diamond ring
  float moon = su_moon();
  if (moon > 0.001){
    float a = 1.0 - clamp(uClash, 0.0, 1.0);
    vec2 m = su_moon_at();
    float ta;
    // the moon stands on the blade's side facing the eye, so the blade never hides it
    vec2 eye = normalize(ro.xz + vec2(1e-4, 0.0));
    vec3 mc = vec3(eye.x*0.6, m.y, eye.y*0.6);
    float dm = rayPtRaw(ro, rd, mc, ta);
    // the moon's disc hides the aura, the rain and the wind behind it
    col *= 1.0 - smoothstep(SU_MOON*1.02, SU_MOON*0.75, dm)*moon;
    // the corona round the moon: a thin bright ring and a soft streaming glow outside it
    float streams = 0.7 + 0.3*vn(vec2(atan(rd.y, rd.x)*3.0, a*2.0));
    col += (SU_WHITE*halo(abs(dm - SU_MOON), max(0.12, px))*1.6 + mix(SU_WHITE, SU_GOLD, 0.5)*halo(max(dm - SU_MOON, 0.0), 1.4)*0.7*streams)*moon;
    // the diamond: one blinding point on the ring's edge as the moon slides off
    float diamond = exp(-pow((a - 0.32)/0.11, 2.0));
    vec3 at = mc + vec3(-eye.y, 0.0, eye.x)*SU_MOON*0.7 - vec3(0.0, SU_MOON*0.7, 0.0);
    col += fxFlare(ro, rd, at, px, 0.35, 11.0, 4.0, 0.3, SU_GOLD)*diamond*2.2;
  }
  return su_sky(col);
}

// the solar flare's eruption (layer 1): a great prominence tearing up off the blade, its flash,
// its ring of light and the sparks flung off it as it snaps
vec3 su_eruption(vec3 ro, vec3 rd, float px){
  float q = su_flareQ();
  if (q < 0.0) return vec3(0.0);
  float k = su_flareK(), L = uLength;
  float side = h11(k*3.7 + uSeed);
  float y0 = L*(0.2 + 0.4*h11(k*5.3 + 1.0));
  float span = 3.5 + 2.5*h11(k*2.9);
  // it climbs fast and slows, held at its height, then snaps and fades from its top
  float rise = 1.0 - pow(1.0 - smoothstep(0.0, 0.45, q), 3.0);
  float H = 0.8 + 8.0*rise;
  float life = smoothstep(0.0, 0.03, q)*(1.0 - smoothstep(0.6, 1.0, q));
  float snap = smoothstep(0.5, 0.75, q);
  float s;
  vec3 col = vec3(0.0);
  float mid = raySegRaw(ro, rd, around(0.35 + 0.5*H, side, y0), around(0.35 + 0.5*H, side, y0 + span), s);
  if (mid < 0.5*H + 6.0){
    float best = 1e3, bs = 0.0;
    vec3 prev = around(0.35, side, y0);
    for (int j = 1; j <= 14; j++){
      float f = float(j)/14.0;
      // its loop twists as it rises, a magnetic rope
      float tw = 0.04*sin(f*9.0 + uTime*3.0)*rise;
      vec3 p = around(0.35 + H*sin(3.1416*f), side + tw, y0 + span*f + 0.6*H*sin(6.2832*f)*0.15);
      float d = raySeg(ro, rd, prev, p, s);
      if (d < best){ best = d; bs = (float(j) - 1.0 + s)/14.0; }
      prev = p;
    }
    float top = sin(3.1416*bs);
    // as it snaps its top is torn away first
    float torn = 1.0 - snap*smoothstep(0.2, 0.8, top);
    float w = 0.25 + 0.6*top*rise;
    float flow = 0.7 + 0.3*sin(bs*30.0 - uTime*12.0);
    col += (SU_WHITE*halo(best, max(w*0.5, px))*3.0*flow + SU_GOLD*halo(best, w*1.6)*1.4 + SU_ORANGE*halo(best, w*4.0)*0.6)*torn;
  }
  // the flash at its feet as it tears out
  float flash = smoothstep(0.0, 0.02, q)*(1.0 - smoothstep(0.03, 0.25, q));
  col += fxFlare(ro, rd, around(0.4, side, y0 + 0.5*span), px, 0.5, 10.0, 6.0, 0.3, SU_GOLD)*flash*2.0;
  // the ring of light bursting out round the blade
  col += fxShock(ro, rd, px, y0 + 0.5*span, clamp(q*1.8, 0.0, 1.0), 8.0, SU_GOLD*1.6);
  // the sparks flung off its top as it snaps
  vec3 at = around(0.35 + 8.8, side, y0 + 0.5*span);
  col += rxSparkShower(ro, rd, px, at, clamp((q - 0.5)*2.2, -1.0, 1.0), 18.0, 7.0, k, SU_WHITE*1.4, SU_ORANGE);
  return col*life*roomAt(around(0.35 + 0.5*H, side, y0));
}

// world i of the Orbiting worlds (layer 3): its centre, on its own tilted orbit round the star
vec3 su_world(float i){
  float L = uLength;
  float R = 5.0 + 2.0*i;
  float a = uTime*(0.07 - 0.015*i) + i*0.37 + uSeed;
  float tilt = 0.25 + 0.2*i;
  float yc = L*(0.35 + 0.22*i);
  vec3 p = around(R, a, 0.0);
  return vec3(p.x, yc + tilt*p.z, p.z);
}

// the worlds' faint light where the star lights them
vec3 sig_orbit(vec3 ro, vec3 rd, float px){
  vec3 acc = vec3(0.0);
  if (uFx <= 0.0 || part(3.0) < 0.5) return acc;
  for (int i = 0; i < 3; i++){
    vec3 c = su_world(float(i));
    float t;
    acc += SU_GOLD*halo(rayPt(ro, rd, c, t), 2.6)*0.2*roomAt(c);
  }
  return acc*uFx;
}

// the Orbiting worlds: three small worlds, lit on the side that faces the star
vec4 sig_orbit_solid(vec3 ro, vec3 rd, float px){
  vec4 res = vec4(0.0);
  if (uFx <= 0.0 || part(3.0) < 0.5) return res;
  for (int i = 0; i < 3; i++){
    float fi = float(i);
    vec3 c = su_world(fi);
    float size = fi < 0.5 ? 1.0 : (fi < 1.5 ? 1.25 : 1.8);
    vec3 n;
    float cov = xBall(ro, rd, c, size, 1.0, px, n);
    if (cov <= 0.0) continue;
    // lit from the blade, the star at its middle height
    vec3 toStar = normalize(vec3(0.0, uLength*0.5, 0.0) - c);
    float lit = smoothstep(-0.15, 0.6, dot(n, toStar));
    vec3 base;
    if (fi < 0.5){
      base = vec3(0.55, 0.2, 0.1)*(0.8 + 0.4*vn(n.xy*6.0 + vec2(n.z*3.0)));
    } else if (fi < 1.5){
      float land = smoothstep(0.5, 0.6, vn(vec2(atan(n.z, n.x)*2.0 + uTime*0.3, n.y*3.0)));
      base = mix(vec3(0.1, 0.3, 0.7), vec3(0.2, 0.55, 0.25), land);
    } else {
      base = mix(vec3(0.85, 0.6, 0.3), vec3(0.55, 0.32, 0.15), 0.5 + 0.5*sin(n.y*18.0 + vn(vec2(n.y*6.0, uTime*0.2))*2.0));
    }
    // the night side faintly warm with the star's glow, the day side bright, a hot rim at the edge
    vec3 col = base*(0.1 + 2.2*lit) + SU_ORANGE*pow(1.0 - abs(dot(n, -rd)), 3.0)*0.5*lit;
    float a = cov*roomAt(c);
    res = vec4(mix(res.rgb, col, a), max(res.a, a));
  }
  return vec4(su_sky(res.rgb), res.a*uFx);
}

// the Embers (layer 4, 02/12/2026, Sol: "more abundant, not as packed", like the embers round an
// embered knight in Dark Souls 3, or Sekiro's): one loose layer of them on a shell R round the
// blade, from y0 to y1, ch units between them up it; each cell of the shell may hold one (fill of
// them do), drifting up at its own pace, swaying from side to side as it rises, a small flake
// tumbling as it goes, so it flickers from a thin sliver to a broad chip and back; it is born
// yellow white, cools through orange to a deep red and goes out
vec3 su_ember_shell(vec3 ro, vec3 rd, float px, float R, float y0, float y1, float ch, float fill, float seed){
  vec3 acc = vec3(0.0);
  vec2 ts = shT(ro, rd, R);
  if (ts.y <= 0.0) return acc;
  float circ = 6.2832*R;
  float n = max(floor(circ/ch), 3.0);
  float cw = circ/n;
  for (int k = 0; k < 2; k++){
    vec2 q;
    float w = shAt(ro, rd, R, k == 0 ? ts.x : ts.y, y0, y1, 1.5, q);
    if (w <= 0.001) continue;
    // each column of cells rises at its own pace, and the shell turns slowly
    float a = fract(q.x + 0.012*uTime + 0.07*seed)*n;
    float col_ = floor(a);
    float rise = 2.2 + 2.6*h11(col_*3.7 + seed*11.0);
    float y = (q.y - rise*uTime)/ch;
    vec2 cell = vec2(col_, floor(y));
    vec2 h = h22(cell + vec2(seed*13.1, seed*7.7));
    if (h.x > fill) continue;
    float h3 = h11(cell.x*5.3 + cell.y*1.7 + seed);
    // its sway, in the cell's own units, kept inside it
    float sway = 0.22*sin(uTime*(0.9 + 1.3*h.y) + h3*40.0) + 0.08*sin(uTime*(2.7 + h3) + h.x*20.0);
    vec2 c = vec2(0.5 + sway, 0.3 + 0.4*h3);
    vec2 f = (fract(vec2(a, y)) - c)*vec2(cw, ch);
    // the flake: about 0.3 units long, tumbling: its width swings with its turn
    float spin = uTime*(2.5 + 4.0*h.y) + h3*30.0;
    float face = abs(cos(spin));
    float lean = h.x*12.0 + 0.6*sin(spin*0.5);
    vec2 g = rot(lean)*f;
    float len = 0.22 + 0.16*h3;
    float wid = len*(0.18 + 0.6*face);
    float d = length(g/vec2(wid, len));
    // its life: born, burning, going out, each on its own clock
    float life = fract(uTime*(0.18 + 0.2*h.y) + h3*7.0);
    float on = smoothstep(0.0, 0.08, life)*(1.0 - smoothstep(0.7, 1.0, life));
    float heat = 1.0 - life;
    vec3 c1 = mix(SU_RED*0.9, SU_ORANGE, smoothstep(0.2, 0.55, heat));
    c1 = mix(c1, mix(SU_WHITE, SU_GOLD, 0.4), smoothstep(0.7, 1.0, heat));
    float bright = (0.55 + 0.75*face)*(0.6 + 0.6*heat);
    // its core sharp and small, never under a pixel, and a soft glow round it
    float core = exp(-d*d*1.6);
    float pxd = length(f)/max(px, 1e-3);
    core = max(core, exp(-pxd*pxd)*0.5*(0.4 + 0.6*face));
    float glow = halo(length(f), len*3.5)*0.3;
    // they thin out high above the tip
    float fade = 1.0 - smoothstep(uLength + 2.0, y1, q.y);
    acc += (c1*core*3.2 + c1*glow)*bright*on*fade*w;
  }
  return acc;
}
