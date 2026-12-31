// Veluna's living wallpaper in two passes. `silk` lights one sheet of folded
// silk as a height field and may be drawn smaller than the screen; `screen`
// puts it on the screen and raymarches the glass V in front of it, only over
// the square the V can reach.
cbuffer Scene : register(b0) {
    float4 frame;       // width and height drawn to, seconds, brightness
    float4 ramp[6];     // from the deepest shade to the lightest, as shown
    float4 warm;        // the light from the side, as shown
    float4 pointer;     // where it is on the silk; z: how much of the V shows, w: unit
    float4 ring[4];     // clicks on the desktop: where, and seconds since
    float4 turn[3];     // the V's rotation, by rows
    float4 mark;        // the V's middle and half width in pixels; w: silk pixels per pixel
    float4 lattice[41]; // the noise's slopes, turned by the program every frame
};
Texture2D<float4> cloth : register(t0);
Texture2D<float2> outline : register(t1);
SamplerState even : register(s0);

float4 cover(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
}

float2 slope(int x, int y, bool fine) {
    return fine ? lattice[16 + clamp(y - 3, 0, 4) * 5 + clamp(x - 9, 0, 4)].xy
                : lattice[clamp(y - 5, 0, 3) * 4 + clamp(x - 1, 0, 3)].xy;
}
float wander(float2 p, bool fine) {
    float2 cell = floor(p), f = p - cell;
    float2 u = f * f * f * (f * (f * 6 - 15) + 10);
    int x = (int)cell.x, y = (int)cell.y;
    return lerp(lerp(dot(slope(x, y, fine), f), dot(slope(x + 1, y, fine), f - float2(1, 0)), u.x),
                lerp(dot(slope(x, y + 1, fine), f - float2(0, 1)), dot(slope(x + 1, y + 1, fine), f - float2(1, 1)), u.x), u.y);
}
// How high the silk lies: broad folds, narrow pleats in them, fine threads,
// a swell under the pointer and the rings of a click.
float height(float2 p) {
    float a = p.x * .8139 + p.y * .5810, b = p.y * .8139 - p.x * .5810;
    float w1 = wander(float2(a * .9 + 3, b * .9 + 7), false);
    float w2 = wander(float2(a * 1.3 + 11 + w1 * 1.2, b * .8 + 5 + w1), true);
    float u = b * 1.55 + w1 * 1.15 + w2 * .75 + .12 * sin(a * 2.1);
    float wave = u * 5.2, h = pow(max(sin(wave + .62 * cos(wave)) * .5 + .5, 0), 1.35);
    float2 q = p - pointer.xy;
    float rings = exp(-dot(q, q) * 9) * .045;
    for (int i = 0; i < 4; i++) {
        float age = ring[i].z;
        [branch] if (age < 3) {
            float from = length(p - ring[i].xy), at = from - age * .42;
            rings += .020 * sin(at * 46) * exp(-at * at * 160) * exp(-age * 1.5) * smoothstep(0, .12, age);
        }
    }
    float threads = sin(u * 64 + w2 * 22 + a * 3) * .0021 * (.2 + .8 * h) + sin(u * 31 + w1 * 14) * .0042 * h
        + sin(u * 139 + w2 * 40) * .00042 * h;
    return h * .40 + .05 * sin(u * 13 + w2 * 6) * (.4 + .6 * h) + w2 * .16 + threads + rings;
}
float3 shadeAt(float t) {
    static const float stops[6] = { 0, .2, .42, .62, .8, 1 };
    float3 c = ramp[0].rgb;
    for (int i = 0; i < 5; i++) c = lerp(c, ramp[i + 1].rgb, saturate((saturate(t) - stops[i]) / (stops[i + 1] - stops[i])));
    return pow(max(c, 0), 2.2);
}
float3 linearOf(float3 c) { return pow(max(c, 0), 2.2); }

float4 silk(float4 at : SV_Position) : SV_Target {
    float2 X = at.xy / frame.xy;
    float wide = frame.x / frame.y;
    float2 p = (X - .5) * float2(1.28, 1.28 / wide);
    if (wide < 1.6) p *= wide / 1.6;
    float e = 1.28 / frame.x * 1.1;
    float h = height(p);
    float3 n = normalize(float3((h - height(p + float2(e, 0))) / e, (h - height(p + float2(0, e))) / e, 1));
    float key = saturate(dot(n, normalize(float3(-.55, -.75, .45))));
    float rim = saturate(dot(n, normalize(float3(.9, .35, .25))));
    float2 f = (X - float2(.72, .55)) / float2(.42, .62), g = (X - float2(.80, .58)) / float2(.46, .60);
    float focus = exp(-dot(f, f)), contrast = .62 + .38 * focus;
    float3 c = shadeAt(.045 + .92 * pow(key, 1.55) * contrast + .13 * h);
    float glow = pow(rim, 2.1) * exp(-dot(g, g) * .9);
    float3 side = linearOf(warm.rgb), between = lerp(linearOf(ramp[3].rgb), side, .66) * float3(1, .70, .98);
    c += lerp(between, side * 1.12 + float3(.05, .03, 0), smoothstep(.05, .55, glow)) * glow * 2.15;
    c += linearOf(ramp[2].rgb) * pow(rim, 2.6) * 1.5 * (1 - focus * .5);
    float3 film = .5 + .5 * cos(float3(0, 1.9, 3.9) + n.z * 7 + h * 2);
    c *= lerp(1, .62 + .76 * film, .16);
    float shine = saturate(dot(n, normalize(float3(-.4, -.7, .9))));
    c += (pow(shine, 40) * .75 + pow(shine, 260) * .95) * contrast * lerp(1, ramp[4].rgb, .35);
    float2 dust = at.xy / max(1, frame.x / 960), cell = floor(dust / 3);
    float chance = frac(sin(dot(cell, float2(127.1, 311.7))) * 43758.5453);
    c += step(.9965, chance) * (.5 + .5 * sin(frame.z * 1.7 + chance * 80)) * smoothstep(1.4, .2, length(dust - cell * 3 - 1.5))
        * (key * key * 1.6 + glow * 1.2) * lerp(1, ramp[4].rgb, .3);
    c *= pow(saturate(.30 + h * 1.75), .9) * frame.w * 1.16;
    c = max(lerp(dot(c, float3(.25, .65, .10)), c, 1.03), 0);
    c = saturate(c / (1 + c * .20) * 1.16);
    c = pow(c, 1 / 2.2);
    return float4(lerp(c, c * c * (3 - 2 * c), .32), 1);
}

// `p` in the screen's pixels, of which the silk may have fewer.
float3 behind(float2 p, float level) { return cloth.SampleLevel(even, p * mark.w / frame.xy, level).rgb; }
float3 blurred(float2 p, float reach) {
    float level = max(0, log2(reach * mark.w * .62));
    float3 c = behind(p, level) * 2;
    for (int i = 0; i < 10; i++) {
        float a = i * 2.39996;
        c += behind(p + float2(cos(a), sin(a)) * sqrt((i + .7) / 10) * reach, level);
    }
    return c / 12;
}
// Distances to the two halves of the V: the front ribbon and the rear one.
float2 halves(float2 p) {
    return outline.SampleLevel(even, p * float2(.4, -.5) + .5, 0) * .8 + length(max(abs(p) - float2(1.22, .97), 0));
}
float thick(float d, float z, float deep, float soft) {
    float2 w = float2(d + soft, abs(z) - deep + soft);
    return min(max(w.x, w.y), 0) + length(max(w, 0)) - soft;
}
float2 solid(float3 p) {
    float2 d = halves(p.xy);
    float front = .13 - .10 * smoothstep(.2, .75, -p.y) - .05 * p.x * p.x;
    float rear = -.17 + .30 * smoothstep(.12, 1.05, p.x) * smoothstep(-.4, .5, p.y);
    float a = thick(d.x, p.z - front, .085, .06), b = thick(d.y, p.z - rear, .075, .055);
    return a < b ? float2(a, 0) : float2(b, 1);
}
// A studio for the V to reflect: a soft box above, a strip of light at the
// left and the silk's own warm light at the right.
float3 studio(float3 r) {
    float3 c = lerp(float3(.02, .03, .07), float3(.16, .26, .52), smoothstep(.1, .95, r.y * .5 + .5));
    c += float3(1, .99, .97) * 2.3 * smoothstep(.62, .80, r.y + .18 * r.x) * (1 - smoothstep(.2, .55, abs(r.x + .35)));
    c += float3(.75, .88, 1) * 1.5 * (1 - smoothstep(.02, .09, abs(r.x + .78 - .1 * r.y)));
    return c + pow(max(warm.rgb, 0), 1.8) * 1.9 * smoothstep(.45, .9, r.x) * (1 - smoothstep(-.1, .7, abs(r.y + .15)));
}
float3 grain(float3 c, float2 at) {
    // Breaks the bands that slow dark gradients show in eight bits.
    return c + (frac(sin(dot(at, float2(12.9898, 78.233))) * 43758.5453) - .5) / 140;
}

float4 plain(float4 at : SV_Position) : SV_Target { return float4(grain(behind(at.xy, 0), at.xy), 1); }

float4 glass(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy, q = (p - mark.xy) / mark.z;
    q.y = -q.y;
    float3 under = behind(p, 0);
    float2 shade = halves(q - float2(.10, -.20));
    float close = min(shade.x, shade.y), shown = pointer.z, unit = pointer.w;
    float2 rim = saturate((float2(1.75, 1.45) - abs(q)) / .2);
    float fade = rim.x * rim.y;
    under *= 1 - .42 * shown * fade * (1 - smoothstep(-.12, .42, close));
    under += blurred(p, 40 * unit) * shown * fade * .22 * exp(-pow((close - .02) / .16, 2));
    float3x3 m = float3x3(turn[0].xyz, turn[1].xyz, turn[2].xyz);
    float3 from = mul(float3(q * 1.16, 3.4), m), way = mul(normalize(float3(-q * .055, -1)), m);
    float t = 2.6, least = 9, best = t, pixel = 1.2 / mark.z;
    bool hit = false;
    float2 d;
    [loop] for (int i = 0; i < 56; i++) {
        d = solid(from + way * t);
        if (d.x < least) { least = d.x; best = t; }
        if (d.x < .0012) { hit = true; break; }
        t += d.x * .82;
        if (t > 4.6) break;
    }
    float covered = hit ? 1 : 1 - smoothstep(0, pixel * 1.6, least);
    [branch] if (covered > .001) {
        float3 h = from + way * (hit ? t : best);
        d = solid(h);
        float2 e = float2(1, -1) * .004;
        float3 n = mul(m, normalize(e.xyy * solid(h + e.xyy).x + e.yyx * solid(h + e.yyx).x
            + e.yxy * solid(h + e.yxy).x + e.xxx * solid(h + e.xxx).x));
        float facing = saturate(n.z);
        float3 r = reflect(float3(0, 0, -1), n);
        float2 bend = float2(-n.x, n.y) * (.30 + .55 * pow(1 - facing, .7)) * mark.z;
        float3 through = float3(blurred(p + bend * .94, 5 * unit).r, blurred(p + bend, 5 * unit).g, blurred(p + bend * 1.07, 5 * unit).b);
        float mirror = .05 + .95 * pow(1 - facing, 3.2), front = 1 - d.y;
        float light = saturate(dot(n, normalize(float3(-.45, .7, .6))));
        float3 pearl = lerp(float3(.60, .66, .80), 1, front) * (.40 + .80 * light)
            + warm.rgb * warm.rgb * .35 * saturate(dot(n, normalize(float3(.9, -.25, .35))));
        float3 c = lerp(through * 1.30 + .05, pearl, lerp(.34, .66, front));
        if (d.y > .5) c *= lerp(.34, 1, smoothstep(-.02, .26, halves(h.xy + float2(-.05, .03)).x));
        c = lerp(c, studio(r), mirror * .85) + studio(r) * .13;
        c += pow(saturate(dot(r, normalize(float3(-.5, .75, .55)))), 60);
        float2 own = halves(h.xy);
        float edge = 1 - smoothstep(0, .05, abs((d.y < .5 ? own.x : own.y) + .028));
        c += edge * (.10 + .34 * saturate(dot(n.xy, float2(-.5, .85))));
        under = lerp(under, c, covered * shown);
    }
    return float4(grain(under, p), 1);
}

// The glass of the menu bar, the island and the Dock. It is drawn here, by the
// picture that lies behind it, so the silk truly bends in its edges, the
// island's light falls on the silk, and drops that come close flow together.
// Lengths are in the design's pixels: `state.x` screen pixels make one.
cbuffer Panes : register(b1) {
    float4 box[8];   // middle and half size
    float4 look[8];  // roundness, frost, blackness, how much of it shows
    float4 glow;     // the island's light, and how strong it is
    float4 state;    // unit, seconds, how far drops reach for each other, how many
    float4 lamp;     // the pointer, which draws the rims' light a little
};
// How far `p` is from a box, below zero inside, and which way is out.
float3 away(float2 p, float4 b, float round) {
    float2 k = p - b.xy, a = abs(k) - b.zw + round, g = float2(k.x < 0 ? -1 : 1, k.y < 0 ? -1 : 1);
    float d = length(max(a, 0)) + min(max(a.x, a.y), 0) - round;
    float2 n = a.x > 0 && a.y > 0 ? normalize(a) * g : a.x > a.y ? float2(g.x, 0) : float2(0, g.y);
    return float3(d, n);
}
float4 panes(float4 at : SV_Position) : SV_Target {
    float unit = state.x;
    float2 p = at.xy / unit;
    float d = 1e4, fall = 1e4, lit = 1e4, wide = 1;
    float2 n = float2(0, 1);
    float3 kind = 0;
    [loop] for (int i = 0; i < (int)state.w; i++) {
        [branch] if (look[i].w > .004) {
            float4 b = box[i];
            float3 one = away(p, b, look[i].x);
            float reach = max(state.z, .01);
            float h = d > 1e3 ? 1 : saturate(.5 + .5 * (d - one.x) / reach);
            d = lerp(d, one.x, h) - reach * h * (1 - h);
            n = lerp(n, one.yz, h);
            kind = lerp(kind, look[i].yzw, h);
            wide = lerp(wide, b.w, h);
            if (i < 2) lit = min(lit, one.x);
            fall = min(fall, away(p - float2(0, 7), b, look[i].x).x + (1 - look[i].w) * 40);
        }
    }
    float3 c = behind(at.xy, 0);
    c *= 1 - .40 * max(exp(-max(fall, 0) / 17) - .02, 0);
    float far = max(lit, 0);
    c += glow.rgb * glow.w * max(exp(-far / 46) * .26 + exp(-far / 9) * .20 - .016, 0);
    [branch] if (d < 1.5) {
        n = normalize(n + 1e-5);
        // Black glass for the island; the sheet that chooses icons has light in it.
        float dark = saturate(kind.y), light = saturate(-kind.y);
        float edge = min(16, wide * .92), m = pow(1 - saturate(-d / edge), 2.3);
        float2 from = (p - n * m * 26) * unit, apart = n * m * 7 * unit;
        float frost = max(kind.x, 1);
        float3 r = blurred(from, frost * unit);
        r.r = lerp(r.r, blurred(from - apart, frost * .6 * unit).r, m);
        r.b = lerp(r.b, blurred(from + apart, frost * .6 * unit).b, m);
        float bright = dot(r, float3(.3, .6, .1));
        r = max(lerp(bright.xxx, r, 1.28), 0);
        // Bright silk is held down, so that white text reads over any of it.
        r = lerp(r * (1 - .48 * smoothstep(.22, .80, bright)) * .70 + .020, r * 1.06 + float3(.050, .056, .078), light);
        r *= lerp(1, .80, smoothstep(8, 16, frost));
        r = lerp(r, float3(.006, .007, .011) + glow.rgb * glow.w * .05 * m, dark * .985 * smoothstep(-.5, 5, -d));
        float2 to = normalize(lerp(float2(-.45, -.89), normalize(lamp.xy - p + .01), .30));
        float f = dot(n, to), high = pow(max(f, 0), 1.5), low = pow(max(-f, 0), 2);
        float rim = saturate(.5 + (.62 - abs(d + .95)) * max(unit, 1.15));
        float3 rimmed = lerp(1, 1 + glow.rgb * glow.w * .6, dark);
        r += rimmed * rim * (.085 + .56 * high + .24 * low) * lerp(1, .62, dark) + rimmed * rim * light * .16;
        r += m * (.15 * high + .05 * low) * lerp(1, .55, dark) + glow.rgb * glow.w * m * dark * .18;
        r *= 1 - .22 * (1 - smoothstep(.1, 1.3, abs(d + 2.4))) * (1 - dark);
        c = lerp(c, r, saturate(.5 - d * unit) * kind.z);
    }
    return float4(grain(c, at.xy), 1);
}
