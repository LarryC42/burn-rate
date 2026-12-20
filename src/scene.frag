// Burn-rate scene: a ray-marched glass tower.
// The #version line and the shared geometry #defines (Y0, Y1, TUBE_R, RING_R,
// CLOCK_Y, CLOCK_R, PILL_C, PILL_HL, PILL_R, TICK_AZ) are prepended from Rust so
// the UI overlay can project labels onto exactly the same geometry.

in vec2 vUv;
out vec4 fragColor;

uniform vec2 uRes;      // framebuffer size in pixels
uniform float uTime;
uniform vec3 uRo;       // camera position
uniform vec3 uTa;       // camera target
uniform float uFocal;   // focal length in units of screen height
uniform float uCur;     // schedule position, 0..1
uniform float uTgt;     // user's usage, 0..1
uniform float uFill;    // 0..1: how much of the comparison cylinder is shown
uniform float uClock;   // 0..1: countdown ring visibility
uniform vec3 uAccent;   // plasma colour
uniform vec3 uHMS;      // countdown hours, minutes, seconds
uniform float uSecFrac; // fraction of the current second remaining
uniform float uFocus;   // 1 when the input pill has keyboard focus
uniform vec4 uPanel;    // settings panel: centre xy, half size (uv units)
uniform float uPanelVis;

const float TAU = 6.2831853;

float gYCur, gYTgt, gClockY;
int gId; // which glass part mapGlass found closest

// ---------------------------------------------------------------- noise ----
float hash11(float p) { p = fract(p * .1031); p *= p + 33.33; p *= p + p; return fract(p); }
float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * .1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
vec2 hash22(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(.1031, .1030, .0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}
float noise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3. - 2. * f);
    return mix(mix(hash21(i), hash21(i + vec2(1, 0)), f.x),
               mix(hash21(i + vec2(0, 1)), hash21(i + vec2(1, 1)), f.x), f.y);
}
float noise3(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3. - 2. * f);
    float n = i.x + i.y * 57. + i.z * 113.;
    return mix(mix(mix(hash11(n), hash11(n + 1.), f.x), mix(hash11(n + 57.), hash11(n + 58.), f.x), f.y),
               mix(mix(hash11(n + 113.), hash11(n + 114.), f.x), mix(hash11(n + 170.), hash11(n + 171.), f.x), f.y), f.z);
}
float fbm2(vec2 p) {
    float a = .5, s = 0.;
    for (int i = 0; i < 4; i++) { s += a * noise2(p); p = p * 2.03 + vec2(17.1, 9.2); a *= .5; }
    return s;
}

// ------------------------------------------------------------- geometry ----
float sdCyl(vec3 p, float r, float y0, float y1) {
    vec2 d = vec2(length(p.xz) - r, abs(p.y - .5 * (y0 + y1)) - .5 * (y1 - y0));
    return min(max(d.x, d.y), 0.) + length(max(d, 0.));
}

// Metal: stepped base, top cap, collars and the central pole.
float mapOpaque(vec3 p) {
    float d = sdCyl(p, 1.36, 0., .12) - .02;
    d = min(d, sdCyl(p, 1.17, .12, .28) - .02);
    d = min(d, sdCyl(p, 1.17, 4.02, 4.10) - .02);
    d = min(d, sdCyl(p, .14, .28, .46) - .02);
    d = min(d, sdCyl(p, .14, 3.84, 4.02) - .02);
    d = min(d, sdCyl(p, .04, .3, 4.0));
    return d;
}

// Flat glass flange hugging the outside of the tube.
float flange(float r, float py, float y) {
    vec2 q = vec2(r - RING_R, py - y);
    return length(max(abs(q) - vec2(.085, .022), 0.)) - .03;
}

// Countdown ring: eight curved glass plates joined by rails and beads.
float mapClock(vec3 p, float r) {
    vec2 b = vec2(abs(r - CLOCK_R) - .16, abs(p.y - gClockY) - .50);
    float bd = length(max(b, 0.));
    if (bd > .25) return bd;
    float th = atan(p.x, p.z);
    float sp = TAU / 8.;
    float k = floor(th / sp + .5);
    float tl = (th - k * sp) * CLOCK_R;
    vec3 q = vec3(tl, p.y - gClockY, r - CLOCK_R);
    float panel = length(max(abs(q) - vec3(.60, .36, .010), 0.)) - .03;
    float rails = length(vec2(q.z, abs(q.y) - .415)) - .028;
    float tj = abs(tl) - sp * .5 * CLOCK_R;
    float joint = length(vec3(max(abs(tj) - .13, 0.), q.y, q.z)) - .065;
    return min(panel, min(rails, joint));
}

// All glass, as a signed distance. Sets gId: 1 tube, 2 spiral, 3 schedule ring,
// 4 usage ring, 5 clock, 6 input pill.
float mapGlass(vec3 p) {
    float r = length(p.xz);
    float d = max(abs(r - TUBE_R) - .02, abs(p.y - 2.15) - 1.85);
    gId = 1;

    if (r < .75) {
        float a = atan(p.z, p.x) + uTime * .4;
        const float pitch = .74;
        float dy = p.y - pitch * a / TAU;
        dy -= pitch * floor(dy / pitch + .5);
        float hel = length(vec2(r - .44, dy * .97)) - .07;
        hel = max(hel, abs(p.y - 2.15) - 1.70);
        if (hel < d) { d = hel; gId = 2; }
    } else {
        float hb = r - .55;
        if (hb < d) { d = hb; gId = 2; }
    }

    float f1 = flange(r, p.y, gYCur);
    if (f1 < d) { d = f1; gId = 3; }
    if (uFill > .01) {
        float f2 = flange(r, p.y, gYTgt);
        if (f2 < d) { d = f2; gId = 4; }
    }
    if (uClock > .01) {
        float c = mapClock(p, r);
        if (c < d) { d = c; gId = 5; }
    }
    vec3 q = p - PILL_C;
    q.x -= clamp(q.x, -PILL_HL, PILL_HL);
    float pl = length(q) - PILL_R;
    if (pl < d) { d = pl; gId = 6; }
    return d;
}

vec3 nGlass(vec3 p) {
    const vec2 e = vec2(1., -1.) * .0015;
    return normalize(e.xyy * mapGlass(p + e.xyy) + e.yyx * mapGlass(p + e.yyx) +
                     e.yxy * mapGlass(p + e.yxy) + e.xxx * mapGlass(p + e.xxx));
}
vec3 nOpaque(vec3 p) {
    const vec2 e = vec2(1., -1.) * .0015;
    return normalize(e.xyy * mapOpaque(p + e.xyy) + e.yyx * mapOpaque(p + e.yyx) +
                     e.yxy * mapOpaque(p + e.yxy) + e.xxx * mapOpaque(p + e.xxx));
}

// ------------------------------------------------------------- lighting ----
// Dark studio: two tall soft boxes, a top light and a floor bounce of the plasma.
vec3 envMap(vec3 d) {
    vec3 c = vec3(.016, .022, .032) * (.6 + .4 * d.y);
    float a = atan(d.x, d.z);
    float e = d.y;
    c += vec3(.95, .97, 1.) * 2.2 * smoothstep(.16, 0., abs(a - .95) - .07) * smoothstep(.85, .35, abs(e - .12));
    c += vec3(.55, .72, 1.) * 1.3 * smoothstep(.20, 0., abs(a + 1.35) - .10) * smoothstep(.85, .35, abs(e - .05));
    c += vec3(1.) * 1.1 * smoothstep(.72, .97, e);
    c += uAccent * .30 * smoothstep(.15, -.7, e);
    return c;
}

// Lightning writhing around the pole, evaluated analytically at the ray's
// closest approach to the tower axis (smooth, and free of march-step banding).
vec3 bolts(vec3 ro, vec3 rd, float tLimit) {
    vec2 A = ro.xz, D = rd.xz;
    float dd = dot(D, D);
    if (dd < 1e-6) return vec3(0.);
    float ts = -dot(A, D) / dd;
    if (ts < 0. || ts > tLimit) return vec3(0.);
    float y = ro.y + rd.y * ts;
    float env = smoothstep(.3, .75, y) * smoothstep(4.0, 3.55, y);
    if (env <= 0.) return vec3(0.);
    float s = (A.x * D.y - A.y * D.x) / sqrt(dd);
    float inFill = uFill * smoothstep(.0, .15, y - min(gYCur, gYTgt)) * smoothstep(.0, .15, max(gYCur, gYTgt) - y);
    vec3 acc = uAccent * (.0007 / (s * s + .0030)); // glow hugging the pole
    for (int i = 0; i < 3; i++) {
        float fi = float(i);
        float tt = uTime * (1.5 + fi * .55);
        float w = (noise2(vec2(y * 2.1 + fi * 13., tt)) - .5) * .50
                + (noise2(vec2(y * 7.0 + fi * 5., tt * 2.3)) - .5) * .15;
        float fl = .6 + .4 * sin(uTime * (9. + fi * 3.7) + fi * 2.) * sin(uTime * (5.3 + fi));
        float d = abs(s - w * env * (.55 + .45 * fi));
        float I = .0009 / (d * d + .00035);
        vec3 c = mix(uAccent, vec3(1.), i == 0 ? .6 : .2);
        acc += c * I * fl * (i == 0 ? 1. : .55) * (1. + .8 * inFill);
    }
    return acc * env;
}

// The comparison cylinder: plasma filling the tube between the two rings.
vec3 fillGlow(vec3 ro, vec3 rd, float tLimit, float jit) {
    if (uFill < .01) return vec3(0.);
    float ya = min(gYCur, gYTgt), yb = max(gYCur, gYTgt);
    if (yb - ya < .002) return vec3(0.);
    vec2 A = ro.xz, D = rd.xz;
    float a = dot(D, D);
    if (a < 1e-6) return vec3(0.);
    float b = dot(A, D);
    float R = TUBE_R - .03;
    float h = b * b - a * (dot(A, A) - R * R);
    if (h <= 0.) return vec3(0.);
    h = sqrt(h);
    float t0 = (-b - h) / a, t1 = (-b + h) / a;
    if (abs(rd.y) > 1e-5) {
        float u0 = (ya - ro.y) / rd.y, u1 = (yb - ro.y) / rd.y;
        t0 = max(t0, min(u0, u1));
        t1 = min(t1, max(u0, u1));
    } else if (ro.y < ya || ro.y > yb) {
        return vec3(0.);
    }
    t0 = max(t0, 0.);
    t1 = min(t1, tLimit);
    if (t1 <= t0) return vec3(0.);
    const int N = 10;
    float dt = (t1 - t0) / float(N);
    float fog = 0., arcs = 0.;
    for (int i = 0; i < N; i++) {
        vec3 p = ro + rd * (t0 + (float(i) + .25 + .5 * jit) * dt);
        float n = noise3(p * vec3(2.4, 1.7, 2.4) + vec3(0., -uTime * .7, uTime * .2));
        float n2 = noise3(p * 5.3 + vec3(uTime * .5, uTime * .9, 0.));
        float edge = smoothstep(0., .12, p.y - ya) * smoothstep(0., .12, yb - p.y);
        fog += (.30 + .55 * n * n) * dt * (.55 + .45 * edge);
        arcs += (pow(1. - abs(2. * n - 1.), 8.) + .5 * pow(1. - abs(2. * n2 - 1.), 10.)) * dt * edge;
    }
    return (uAccent * (fog * .55 + arcs * .9) + vec3(1., .85, .75) * arcs * .22) * uFill;
}

// Seven-segment digit. Returns (distance to lit segments, distance to unlit ones).
float sdSeg(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0., 1.));
}
vec2 digitD(vec2 p, int n) {
    const int M[10] = int[10](0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F);
    p.x -= p.y * .10;
    const float w = .42, h = 1., g = .11;
    float d[7];
    d[0] = sdSeg(p, vec2(-w + g, h), vec2(w - g, h));
    d[1] = sdSeg(p, vec2(w, h - g), vec2(w, g));
    d[2] = sdSeg(p, vec2(w, -g), vec2(w, -h + g));
    d[3] = sdSeg(p, vec2(-w + g, -h), vec2(w - g, -h));
    d[4] = sdSeg(p, vec2(-w, -g), vec2(-w, -h + g));
    d[5] = sdSeg(p, vec2(-w, h - g), vec2(-w, g));
    d[6] = sdSeg(p, vec2(-w + g, 0.), vec2(w - g, 0.));
    int m = M[clamp(n, 0, 9)];
    float on = 1e9, off = 1e9;
    for (int i = 0; i < 7; i++) {
        if (((m >> i) & 1) == 1) on = min(on, d[i]); else off = min(off, d[i]);
    }
    return vec2(on, off);
}

// Glowing readout on the outer face of a clock plate.
vec3 clockFace(vec3 p, float r) {
    float th = atan(p.x, p.z);
    float sp = TAU / 8.;
    float k = floor(th / sp + .5);
    float tl = (th - k * sp) * CLOCK_R;
    float qy = p.y - gClockY;
    vec3 c = vec3(0.);
    if (abs(tl) > .66) {
        // beads between plates
        float pulse = .6 + .4 * sin(uTime * 3. + k * 1.7);
        return uAccent * .8 * pulse * smoothstep(.10, .02, abs(qy));
    }
    if (r < CLOCK_R) return c;
    float bx = max(abs(tl) - .585, abs(qy) - .345);
    c += mix(vec3(.6, .72, .85), uAccent, .5) * .30 * smoothstep(.014, .002, abs(bx));
    if (abs(k) > 1.5) return c;

    int which = int(k) + 1;
    float val = which == 0 ? uHMS.x : (which == 1 ? uHMS.y : uHMS.z);
    float tens = floor(val / 10.), ones = val - tens * 10.;
    vec2 P = vec2(tl, qy - .035);
    const float sc = .15;
    vec2 d1 = digitD((P - vec2(-.150, 0.)) / sc, int(tens));
    vec2 d2 = digitD((P - vec2(.150, 0.)) / sc, int(ones));
    float on = min(d1.x, d2.x), off = min(d1.y, d2.y);
    float core = smoothstep(.13, .06, on);
    float halo = exp(-on * 5.5);
    c += mix(uAccent, vec3(1., .96, .9), .7) * core * 2.4 + uAccent * halo * .9;
    c += vec3(.5, .6, .7) * smoothstep(.10, .05, off) * .035; // unlit, etched segments

    // dial: 60 ticks, lit up to the fraction of the unit remaining
    float prog = which == 2 ? (uHMS.z + uSecFrac) / 60.
               : (which == 1 ? (uHMS.y + uHMS.z / 60.) / 60. : clamp((uHMS.x + uHMS.y / 60.) / 24., 0., 1.));
    float rr = length(P);
    float an = fract(atan(P.x, P.y) / TAU);
    float tick = smoothstep(.30, .12, abs(fract(an * 60.) - .5));
    float major = step(abs(fract(an * 12. + .5) - .5), .5 / 5.);
    float band = smoothstep(mix(.312, .296, major), mix(.318, .302, major), rr) * smoothstep(.342, .336, rr);
    float lit = step(an, prog);
    c += mix(vec3(.45, .55, .65) * .10, uAccent * 1.5, lit) * tick * band;
    return c;
}

// Floor + backdrop for a ray that leaves the tower.
vec3 backdrop(vec3 ro, vec3 rd, vec2 uv, float jit) {
    vec2 c0 = uv - vec2(0., .04);
    vec3 bg = vec3(.004, .006, .009) + vec3(.012, .017, .024) * exp(-dot(c0, c0) * 3.0);
    if (rd.y > -1e-4) return bg;

    float tf = -ro.y / rd.y;
    vec3 pf = ro + rd * tf;
    float rr = length(pf.xz);
    vec3 fc = vec3(.005, .007, .010);

    // tiled floor, anti-aliased from the pixel footprint
    float px = tf / (uFocal * uRes.y);
    vec2 w = vec2(px, px / max(-rd.y, .03));
    vec2 gd = abs(fract(pf.xz + .5) - .5);
    vec2 lw = vec2(.007) + w;
    vec2 m = (1. - smoothstep(vec2(0.), lw, gd)) * (.007 / lw);
    fc += vec3(.045, .06, .08) * max(m.x, m.y) * exp(-rr * .13);

    // pool of plasma light, contact shadows
    fc += uAccent * (.15 / (1. + rr * rr * .45)) * (1. + .8 * uFill);
    fc *= mix(.30, 1., smoothstep(1.3, 2.1, rr));
    vec2 pd = pf.xz - PILL_C.xz;
    pd.x -= clamp(pd.x, -PILL_HL, PILL_HL);
    fc *= mix(.45, 1., smoothstep(.08, .55, length(pd)));

    // glossy reflection of the glowing parts
    vec3 rf = reflect(rd, vec3(0., 1., 0.));
    float fr = .05 + .55 * pow(1. - max(-rd.y, 0.), 5.);
    fc += (bolts(pf, rf, 1e9) * .3 + fillGlow(pf, rf, 1e9, jit)) * fr;

    return mix(bg, fc, exp(-max(rr - 2.5, 0.) * .16));
}

// Drifting plasma haze over the whole window.
vec3 haze(vec2 uv) {
    vec2 q = uv * 1.5;
    q += .55 * vec2(fbm2(q + vec2(uTime * .030, 0.)), fbm2(q + vec2(7.3, -uTime * .025)));
    float f = fbm2(q * 1.4 + vec2(0., -uTime * .02));
    float g = fbm2(q * .7 + vec2(uTime * .012, 3.1));
    vec3 c = mix(vec3(.012, .03, .055), uAccent * .11, smoothstep(.35, .75, g));
    return c * pow(f, 2.4) * .9;
}

// Rising cinders, three parallax layers.
vec3 embers(vec2 uv) {
    vec3 acc = vec3(0.);
    for (int L = 0; L < 3; L++) {
        float fl = float(L);
        float sc = mix(9., 24., fl * .5);
        vec2 p = uv * sc;
        p.y -= uTime * (.55 + .30 * fl);
        p.x += sin(uTime * .25 + fl * 2.1) * .3 + fl * 3.7;
        vec2 id = floor(p), f = fract(p) - .5;
        vec2 h = hash22(id + fl * 31.7);
        float dens = .07 + .22 * exp(-uv.x * uv.x * 4.);
        if (h.x > dens) continue;
        vec2 o = (hash22(id + 11.3) - .5) * .56;
        o.x += sin(uTime * (1. + h.y * 2.) + h.y * 40.) * .10;
        vec2 dv = f - o;
        dv.y *= .5;
        float d = length(dv);
        float tw = pow(.5 + .5 * sin(uTime * (1.2 + h.y * 3.) + h.x * 60.), 2.);
        float size = mix(.045, .030, fl * .5) * (.45 + .75 * h.y);
        float I = smoothstep(size, 0., d) * 1.3 + exp(-d * 20.) * .06;
        vec3 c = mix(vec3(1., .42, .08), uAccent, .45);
        c = mix(c, vec3(1., .9, .7), smoothstep(size * .5, 0., d) * .6);
        acc += c * I * tw * mix(1., .55, fl * .5);
    }
    return acc;
}

void main() {
    vec2 uv = vUv * vec2(uRes.x / uRes.y, 1.) * .5;
    gYCur = mix(Y0, Y1, uCur);
    gYTgt = mix(gYCur, mix(Y0, Y1, uTgt), uFill);
    gClockY = CLOCK_Y + (1. - uClock) * .9;

    vec3 fw = normalize(uTa - uRo);
    vec3 rt = normalize(cross(fw, vec3(0., 1., 0.)));
    vec3 up = cross(rt, fw);
    vec3 ro = uRo;
    vec3 rd = normalize(uv.x * rt + uv.y * up + uFocal * fw);
    vec3 ro0 = ro, rd0 = rd;
    float jit = hash21(gl_FragCoord.xy + fract(uTime) * 91.7);

    // Only march where the ray passes near geometry.
    float tA = 1e9, tB = -1e9;
    {
        vec2 A = ro.xz, D = rd.xz;
        float a = dot(D, D), b = dot(A, D), c = dot(A, A) - 2.45 * 2.45;
        float h = b * b - a * c;
        if (h > 0. && abs(rd.y) > 1e-6) {
            h = sqrt(h);
            float t0 = (-b - h) / a, t1 = (-b + h) / a;
            float u0 = (0. - ro.y) / rd.y, u1 = (6.4 - ro.y) / rd.y;
            t0 = max(t0, min(u0, u1));
            t1 = min(t1, max(u0, u1));
            if (t1 > t0) { tA = min(tA, t0); tB = max(tB, t1); }
        }
    }
    {
        vec3 oc = ro - PILL_C;
        float R = PILL_HL + PILL_R + .05;
        float b = dot(oc, rd), c = dot(oc, oc) - R * R;
        float h = b * b - c;
        if (h > 0.) { h = sqrt(h); tA = min(tA, -b - h); tB = max(tB, -b + h); }
    }

    vec3 col = vec3(0.);
    float trans = 1.;
    float t = max(tA, 0.);
    bool hitO = false;
    float mR1 = 1e9, mR2 = 1e9;
    float prevS = 1.;
    float yMid = .5 * (gYCur + gYTgt);

    if (tA < tB) {
        for (int i = 0; i < 150; i++) {
            vec3 p = ro + rd * t;
            float dO = mapOpaque(p);
            float dG = mapGlass(p);
            int id = gId;
            float r = length(p.xz);
            mR1 = min(mR1, abs(flange(r, p.y, gYCur)));
            mR2 = min(mR2, abs(flange(r, p.y, gYTgt)));
            if (dO < .002) { hitO = true; break; }

            float s = dG < 0. ? -1. : 1.;
            if (s != prevS) {
                // crossed a glass surface
                prevS = s;
                bool entering = s < 0.;
                vec3 n = nGlass(p);
                if (dot(n, rd) > 0.) n = -n;
                float ndv = clamp(-dot(n, rd), 0., 1.);
                float fr = .035 + .965 * pow(1. - ndv, 4.5);
                float vis = id == 5 ? uClock : (id == 4 ? uFill : 1.);

                vec3 c = envMap(reflect(rd, n)) * fr * (entering ? 1. : .45);
                c += vec3(.55, .70, .85) * .010; // faint body scatter
                float near = exp(-abs(p.y - yMid) * 1.1) * step(r, 1.6) * (.45 + uFill);
                c += uAccent * pow(1. - ndv, 2.) * .30 * near;

                if (entering) {
                    if (id == 3 || id == 4) {
                        float ang = atan(p.z, p.x);
                        float nz = noise2(vec2(ang * 5. + uTime * (id == 3 ? 1.6 : -1.6), uTime * .8));
                        c += uAccent * (.22 + 1.1 * nz * nz) * (.35 + .65 * ndv);
                        c += vec3(1., .9, .8) * pow(nz, 5.) * .45;
                    } else if (id == 1) {
                        float az = atan(p.x, p.z);
                        float v = (p.y - Y0) / (Y1 - Y0);
                        if (r > TUBE_R && p.z > 0. && v > -.004 && v < 1.004) {
                            float dMaj = abs(fract(v * 10. + .5) - .5) / 10. * (Y1 - Y0);
                            float dMin = abs(fract(v * 50. + .5) - .5) / 50. * (Y1 - Y0);
                            float mMaj = smoothstep(.010, .004, dMaj) * step(TICK_AZ - .17, az) * step(az, TICK_AZ);
                            float mMin = smoothstep(.008, .003, dMin) * step(TICK_AZ - .07, az) * step(az, TICK_AZ);
                            float spine = smoothstep(.009, .003, abs(az - TICK_AZ) * TUBE_R);
                            vec3 tc = mix(vec3(.75, .85, .95), mix(uAccent, vec3(1.), .35) * 1.5, step(v, uCur));
                            c += tc * (mMaj * .85 + mMin * .40 + spine * .45);
                        }
                    } else if (id == 2) {
                        float ph = fract(p.y * .55 - uTime * .22);
                        float pulse = smoothstep(0., .5, ph) * smoothstep(1., .5, ph);
                        float inF = uFill * step(min(gYCur, gYTgt), p.y) * step(p.y, max(gYCur, gYTgt));
                        c += uAccent * ndv * (.07 + .22 * pulse) * (1. + 1.5 * inF);
                    } else if (id == 5) {
                        c += clockFace(p, r);
                    } else if (id == 6) {
                        c += uAccent * (.05 + .10 * uFocus) * (1. - ndv);
                    }
                }

                col += trans * c * vis;
                trans *= mix(1., (1. - fr * .75) * .975, vis);

                if (id == 6) {
                    // the pill really refracts what is behind it
                    vec3 nr = refract(rd, n, entering ? 1. / 1.28 : 1.28);
                    if (dot(nr, nr) > .5) {
                        ro = p - nr * t;
                        rd = nr;
                        tB = t + 9.;
                    }
                }
            }

            t += max(min(dO, abs(dG)) * .9, .006);
            if (t > tB) break;
        }
    }

    float transG = trans;
    float tLimit = 1e9;
    if (hitO) {
        vec3 p = ro + rd * t;
        vec3 n = nOpaque(p);
        float r = length(p.xz);
        vec3 c;
        if (r < .07 && p.y > .47 && p.y < 3.83) {
            c = mix(uAccent, vec3(1.), .55) * 1.5; // the pole runs hot
        } else {
            float ndv = clamp(-dot(n, rd), 0., 1.);
            float fr = .22 + .78 * pow(1. - ndv, 4.);
            c = vec3(.030, .034, .042) * (.35 + .65 * max(n.y, 0.));
            c += envMap(reflect(rd, n)) * fr * .55;
            vec3 lp = vec3(0., yMid, 0.) - p;
            c += uAccent * .22 * max(dot(n, normalize(lp)), 0.) / (1. + .25 * dot(lp, lp));
            c += uAccent * .10 * exp(-r * 2.5); // spill around the pole collars
        }
        col += trans * c;
        trans = 0.;
        tLimit = t;
    } else {
        col += trans * backdrop(ro, rd, uv, jit);
    }

    // emissive volumes and halos, along the primary ray
    float att = .35 + .65 * transG;
    col += (bolts(ro0, rd0, tLimit) + fillGlow(ro0, rd0, tLimit, jit)) * att;
    col += uAccent * (exp(-mR1 * 9.) * .20 + exp(-mR1 * 2.5) * .04);
    col += uAccent * (exp(-mR2 * 9.) * .20 + exp(-mR2 * 2.5) * .04) * uFill;

    col += haze(uv) * (.45 + .55 * trans);
    col += embers(uv);

    // settings panel: a slab of smoked glass over a dimmed scene
    if (uPanelVis > .001) {
        const float rad = .05;
        vec2 q = abs(uv - uPanel.xy) - uPanel.zw + rad;
        float d = length(max(q, 0.)) + min(max(q.x, q.y), 0.) - rad;
        float inside = smoothstep(.002, -.002, d);
        float up = (uv.y - uPanel.y) / uPanel.w; // -1 bottom .. 1 top
        col *= 1. - uPanelVis * (1. - inside) * (.45 + .4 * exp(-max(d, 0.) * 22.));
        vec3 slab = col * .05 + vec3(.007, .010, .015) + uAccent * .012;
        slab += vec3(.55, .70, .90) * .030 * smoothstep(.2, 1., up);              // sheen toward the top
        slab += vec3(.9, .95, 1.) * .05 * smoothstep(.012, .0, abs(up - .86 + (uv.x - uPanel.x) * .25) * uPanel.w);
        float rim = smoothstep(.007, .0, abs(d + .004));
        slab += mix(vec3(.75, .88, 1.), uAccent, .45) * rim * (.18 + .55 * smoothstep(-.6, 1., up));
        col = mix(col, slab, inside * uPanelVis);
    }

    // tone map, vignette, gamma, dither
    col *= 1. - .55 * dot(uv, uv);
    col = (col * (2.51 * col + .03)) / (col * (2.43 * col + .59) + .14);
    col = pow(clamp(col, 0., 1.), vec3(1. / 2.2));
    col += (hash21(gl_FragCoord.xy * 1.7 + 3.1) - .5) / 255.;
    fragColor = vec4(col, 1.);
}
