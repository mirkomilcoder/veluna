// The silk ribbons of Veluna's wallpaper. Each is a sheet stretched between
// two curves; the light on it depends only on where along (u) and across (v)
// the sheet a pixel lies, so a frame costs a few thousand triangles and one
// short calculation per pixel.
cbuffer Ribbon : register(b0) {
    float4 edge[16];    // xy: the first curve's points, zw: the second's
    float4 ramp[4];     // rgb and where on the ramp
    float4 light;       // turn, phase, strength of each edge's glow
    float4 place;       // points, shadow (0 or 1), shadow strength, reach
    float4 frame;       // width, height, time, shimmer
};
struct Pixel { float4 at : SV_Position; float2 uv : TEXCOORD0; };

float4 curve(float u) {
    int spans = (int)place.x - 3;
    float s = saturate(u) * spans;
    int i = min((int)s, spans - 1);
    float f = s - i, g = 1 - f;
    return (g * g * g * edge[i] + (3 * f * f * f - 6 * f * f + 4) * edge[i + 1]
        + (-3 * f * f * f + 3 * f * f + 3 * f + 1) * edge[i + 2] + f * f * f * edge[i + 3]) / 6;
}
static const uint ALONG = 288, ACROSS = 8;
Pixel sheet(uint id : SV_VertexID) {
    uint quad = id / 6, corner = id % 6;
    uint2 cell = uint2(quad / ACROSS, quad % ACROSS);
    uint2 step = uint2(corner == 1 || corner == 2 || corner == 4, corner == 2 || corner == 4 || corner == 5);
    Pixel o;
    o.uv = float2(cell + step) / float2(ALONG, ACROSS);
    float v = lerp(-place.w, 1 + place.w, o.uv.y);
    float4 ends = curve(o.uv.x);
    float2 p = lerp(ends.xy, ends.zw, v) + place.y * float2(.006, .022);
    o.uv.y = v;
    o.at = float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
    return o;
}
Pixel screen(uint id : SV_VertexID) {
    Pixel o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.at = float4(o.uv.x * 2 - 1, 1 - o.uv.y * 2, 0, 1);
    return o;
}
float vignette(float2 p) {
    float g = saturate(1 - ((p.x - .5) * (p.x - .5) * .5 + (p.y - .5) * (p.y - .5) * .6));
    return (.8 + .2 * g) * (.8 + .2 * saturate((p.x - .05) / .45));
}
// Breaks the bands that slow dark gradients show in eight bits.
// A different value for each colour, so what is left of it has no tint.
float3 grain(float2 at) {
    float3 n = frac(52.9829189 * frac(dot(at, float2(.06711056, .00583715)) + float3(0, .347, .691)));
    return n - .5;
}
float bump(float2 d) { return exp(-dot(d, d)); }

float4 night(Pixel i) : SV_Target {
    float2 p = i.at.xy / frame.xy;
    float3 c = p.y < .55 ? lerp(float3(13, 11, 30), float3(17, 14, 44), p.y / .55)
                         : lerp(float3(17, 14, 44), float3(8, 8, 22), (p.y - .55) / .45);
    float breath = 1 + .16 * sin(frame.z * .21);
    c += breath * bump((p - float2(.80, .10)) / float2(.42, .50)) * float3(38, 30, 96);
    c += bump((p - float2(.10, 1)) / float2(.40, .45)) * float3(16, 40, 72);
    return float4((c * vignette(p) + grain(i.at.xy)) / 255, 1);
}
float4 silk(Pixel i) : SV_Target {
    float2 p = i.at.xy / frame.xy;
    float u = i.uv.x, v = i.uv.y;
    float t = frame.z;
    float drift = frame.w * (.62 * sin(t * .33) + .34 * (sin(t * .52 - 4.2 * u) - sin(-4.2 * u)));
    float th = light.y + drift + light.x * u * 3.14159 + (v - .5) * 2.1 + .35 * sin(6.9115 * u);
    float lit = .5 + .5 * cos(th), sheen = pow(saturate(cos(th)), 9);
    float at = saturate(.72 * lit + .28 * u);
    float3 c = ramp[0].rgb;
    [unroll] for (int k = 0; k < 3; k++)
        c = at > ramp[k].w ? lerp(ramp[k].rgb, ramp[k + 1].rgb, saturate((at - ramp[k].w) / max(ramp[k + 1].w - ramp[k].w, 1e-4))) : c;
    // Threads of the weave: seen only where the light rakes across the sheet,
    // and never finer than the pixels can show.
    float w = v * 150 + 1.6 * sin(5 * u), fine = saturate(1.2 - fwidth(w) * .9);
    sheen *= 1 + .05 * fine * sin(w * 6.2832);
    c += sheen * float3(62, 64, 96);
    // A band of light that travels down the ribbon now and then.
    float run = u * 1.15 + (v - .5) * .16 - (frac(t * .055 + light.y * .13) * 2.6 - .8);
    float ray = exp(-run * run / .016) * saturate(t * .5);
    c += ray * (.35 + .65 * lit) * float3(52, 58, 104);
    float2 side = saturate(float2(v, 1 - v));
    // The rim is never thinner than a pixel and a half: it cannot crawl.
    float thin = max(.012, fwidth(v) * 1.5);
    float2 glow = exp(-side / thin) * .9 + exp(-side / .075) * .42;
    glow *= 1 + .9 * ray;
    c += dot(glow, light.zw) * lerp(float3(150, 140, 255), float3(110, 225, 255), u);
    // The last pixel of the sheet is as solid as the part of it it covers.
    float cover = saturate(min(side.x, side.y) / max(fwidth(v), 1e-5));
    return float4((c * vignette(p) + grain(i.at.xy)) / 255, cover);
}
float4 shade(Pixel i) : SV_Target {
    float out_ = max(-i.uv.y, i.uv.y - 1);
    float a = 1 - smoothstep(-place.w * .7, place.w, out_);
    return float4(0, 0, 0, a * place.z);
}
