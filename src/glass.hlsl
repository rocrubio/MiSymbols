// Glass effect. Two passes share these constants:
//  scene_ps  draws the panel itself: the refracted and blurred screen behind it,
//            the inset surfaces and the content layer.
//  final_ps  puts that on the window with the bubbles that lens it, the floating
//            sheets (drawing card, tone picker), the rim, the shadow and the
//            opening and closing transform.
// All positions are in logical pixels of the panel.

#define SURFACES 4
#define BUBBLES 3
#define SHEETS 2
// The bubble on the grid, which fades with it.
#define CELL_BUBBLE 2

cbuffer Globals : register(b0)
{
    float4 window_;   // window w, h; margin; device pixels per logical pixel
    float4 panel;     // w, h, corner radius, opacity
    float4 open_;     // origin x, y; scale; 1 when the screen behind shows
    float4 tint;      // glass tint rgb and amount
    float4 look;      // saturation, brightness, unused, dark
    float4 solid;     // fallback background
    float4 grid;      // x, y, w, h of the area that slides between views
    float4 slide;     // new offset, new alpha, old offset, old alpha
    float4 surface_rect[SURFACES];
    float4 surface_style[SURFACES]; // radius; the rest unused
    float4 surface_fill[SURFACES];
    float4 bubble_rect[BUBBLES];
    float4 bubble_style[BUBBLES];   // radius, magnification, opacity, tint
    float4 sheet_rect[SHEETS];
    float4 sheet_style[SHEETS];     // radius, opacity, tint amount, unused
    float4 sheet_tint;
    float4 line_color;
    float4 edges;     // grid's top, bottom; length of the fade at each
    float4 left_edges; // the same for the view being left
    float4 extent;    // the size of the panel's layers
};

SamplerState linear_clamp : register(s0);
Texture2D behind_soft : register(t0);
Texture2D behind_blur : register(t1);
Texture2D content : register(t2);
Texture2D previous : register(t3);
Texture2D scene : register(t4);
Texture2D overlay : register(t5);

struct Pixel
{
    float4 position : SV_Position;
};

Pixel fullscreen_vs(uint id : SV_VertexID)
{
    Pixel o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.position = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

// Signed distance to a rounded rectangle given as x, y, w, h.
float distance_to(float2 p, float4 r, float radius)
{
    float2 half_size = r.zw * 0.5;
    float2 q = abs(p - r.xy - half_size) - half_size + radius;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
}

// The outward direction at p.
float2 normal_of(float2 p, float4 r, float radius)
{
    float2 half_size = r.zw * 0.5;
    float2 d = p - r.xy - half_size;
    float2 q = abs(d) - half_size + radius;
    float2 n = (q.x > 0 && q.y > 0) ? normalize(q) : (q.x > q.y ? float2(1, 0) : float2(0, 1));
    return n * sign(d + 1e-5);
}

float coverage(float d)
{
    return saturate(0.5 - d * window_.w);
}

// A thin specular line along an edge, brightest where it faces the light from
// the top left and again, weaker, opposite it.
float rim_light(float d, float2 n)
{
    float line_ = saturate(1.0 - abs(d + 0.75) / 0.85);
    float facing = dot(n, normalize(float2(-0.45, -1.0)));
    float light = 0.22 + 0.78 * pow(saturate(facing), 1.5) + 0.45 * pow(saturate(-facing), 2.0);
    return line_ * light;
}

float3 saturated(float3 c, float amount)
{
    float l = dot(c, float3(0.299, 0.587, 0.114));
    return saturate(l + (c - l) * amount);
}

float3 backdrop(float2 p)
{
    if (open_.w < 0.5)
        return solid.rgb;
    float4 whole = float4(0, 0, panel.x, panel.y);
    float d = distance_to(p, whole, panel.z);
    float2 n = normal_of(p, whole, panel.z);
    // Near the edge the glass is curved: it bends what is behind it inwards.
    float edge = saturate(1.0 + d / 18.0);
    float2 bent = p - n * edge * edge * edge * 8.0;
    float2 size = window_.xy;
    float2 uv = (bent + window_.z) / size;
    float3 blurred = behind_blur.SampleLevel(linear_clamp, uv, 0).rgb;
    // Clearer in the curve, where the refraction shows, with a touch of
    // dispersion.
    float2 split = n * edge * edge * 0.8 / size;
    float3 clear;
    clear.r = behind_soft.SampleLevel(linear_clamp, uv - split, 0).r;
    clear.g = behind_soft.SampleLevel(linear_clamp, uv, 0).g;
    clear.b = behind_soft.SampleLevel(linear_clamp, uv + split, 0).b;
    float3 c = lerp(blurred, clear, edge * edge * 0.25);
    c = saturated(c, look.x) * look.y;
    // Thinner tint in the curve, so that the edge reads as glass.
    return lerp(c, tint.rgb, tint.a * (1.0 - 0.12 * edge * edge));
}

// How much of the grid shows at height y: it fades out towards an edge with
// more content beyond, so that nothing is ever cut by a line.
float grid_fade(float y, float4 e)
{
    float top = e.z > 0.01 ? smoothstep(0.0, e.z, y - e.x) : 1.0;
    // The bottom eases out: the half line stays readable and only reaches
    // nothing at the very edge.
    float t = e.w > 0.01 ? saturate((e.y - y) / e.w) : 1.0;
    return top * t * (2.0 - t);
}

float4 scene_ps(Pixel input) : SV_Target
{
    float2 p = input.position.xy / window_.w;
    float3 c = backdrop(p);

    [unroll] for (int i = 0; i < SURFACES; i++)
    {
        float4 r = surface_rect[i];
        if (r.z <= 0)
            continue;
        float inside = coverage(distance_to(p, r, surface_style[i].x));
        c = lerp(c, surface_fill[i].rgb, surface_fill[i].a * inside);
    }

    float4 ink;
    bool sliding = slide.w > 0.001 || slide.y < 0.999 || abs(slide.x) > 0.01;
    bool in_grid = p.y >= grid.y && p.y < grid.y + grid.w;
    // Not the scrollbar, at the very side.
    bool soft = in_grid && p.x < panel.x - 8.0;
    float now_shows = soft ? grid_fade(p.y, edges) : 1.0;
    if (sliding && in_grid)
    {
        float2 size = extent.xy;
        float4 now = content.SampleLevel(linear_clamp, (p - float2(slide.x, 0)) / size, 0);
        float4 old = previous.SampleLevel(linear_clamp, (p - float2(slide.z, 0)) / size, 0);
        float old_shows = soft ? grid_fade(p.y, left_edges) : 1.0;
        ink = now * slide.y * now_shows + old * slide.w * old_shows;
    }
    else
    {
        ink = content.Load(int3(input.position.xy, 0)) * now_shows;
    }
    c = ink.rgb + c * (1.0 - ink.a);
    return float4(c, 1);
}

float3 seen(float2 p)
{
    return scene.SampleLevel(linear_clamp, p / extent.xy, 0).rgb;
}

float3 frosted(float2 p)
{
    float3 sum = 0;
    float2 size = extent.xy;
    static const float2 taps[9] = {
        float2(0, 0), float2(1, 0.4), float2(-1, -0.4), float2(0.4, -1), float2(-0.4, 1),
        float2(0.75, 0.75), float2(-0.75, 0.75), float2(0.75, -0.75), float2(-0.75, -0.75)
    };
    [unroll] for (int k = 0; k < 9; k++)
        sum += scene.SampleLevel(linear_clamp, (p + taps[k] * 7.0) / size, 3.0).rgb;
    return sum / 9.0;
}

float4 final_ps(Pixel input) : SV_Target
{
    float2 w = input.position.xy / window_.w - window_.z;
    // Undo the opening scale to find the point of the panel.
    float2 q = open_.xy + (w - open_.xy) / open_.z;
    float4 whole = float4(0, 0, panel.x, panel.y);
    float d = distance_to(q, whole, panel.z) * open_.z;

    float inside = coverage(d);
    float far = max(distance_to(q - float2(0, 6), whole, panel.z), 0);
    float near = max(distance_to(q - float2(0, 1), whole, panel.z), 0);
    float shadow = lerp(0.22, 0.40, look.w) * exp(-far * far / 110.0)
        + 0.14 * exp(-near * near / 6.0);
    // Faded out before the window ends.
    shadow *= saturate((window_.z - d) / 6.0);
    if (inside <= 0)
        return float4(0, 0, 0, shadow * panel.w);

    float3 c = seen(q);

    [unroll] for (int i = 0; i < BUBBLES; i++)
    {
        float4 r = bubble_rect[i];
        float opacity = bubble_style[i].z;
        if (opacity <= 0.001)
            continue;
        if (i == CELL_BUBBLE)
            // And never over what lies above the grid.
            opacity *= grid_fade(q.y, edges) * smoothstep(edges.x - 4.0, edges.x, q.y);
        float radius = min(bubble_style[i].x, min(r.z, r.w) * 0.5);
        float db = distance_to(q, r, radius);
        float below = max(distance_to(q - float2(0, 2), r, radius), 0);
        float cover = coverage(db);
        // Only a raised (white) bubble casts a shadow.
        float raised = saturate(bubble_style[i].w * 4.0);
        c *= 1.0 - opacity * raised * 0.12 * exp(-below * below / 10.0) * (1.0 - cover);
        if (cover <= 0)
            continue;
        float2 n = normal_of(q, r, radius);
        float2 centre = r.xy + r.zw * 0.5;
        // A narrow curved rim: what is in the middle stays readable.
        float curve = saturate(1.0 + db / min(8.0, min(r.z, r.w) * 0.28));
        // Magnified in the middle, bent towards the centre in the curved rim.
        // At rest it hardly bends, so that what it marks reads cleanly; pressed,
        // and so magnifying more, it turns into a lens.
        float lens = saturate((bubble_style[i].y - 1.075) * 16.0);
        float bend = lerp(0.0, 1.6, lens);
        float2 at = centre + (q - centre) / bubble_style[i].y - n * curve * curve * bend;
        float2 split = n * curve * curve * curve * 0.3 * lens;
        float3 lensed;
        lensed.r = seen(at + split).r;
        lensed.g = seen(at).g;
        lensed.b = seen(at - split).b;
        float tone = bubble_style[i].w;
        if (tone >= 0)
        {
            // On light glass the ink under the bubble stays dark.
            float bright = saturate((dot(lensed, float3(0.299, 0.587, 0.114)) - 0.25) * 2.0);
            lensed = lerp(lensed, float3(1, 1, 1), tone * lerp(bright, 1.0, look.w));
        }
        else
        {
            lensed *= 1.0 + tone;
        }
        float light = rim_light(db, n) * lerp(0.35, 0.22, look.w);
        lensed = saturate(lensed + light);
        c = lerp(c, lensed, cover * opacity);
    }

    [unroll] for (int j = 0; j < SHEETS; j++)
    {
        float4 r = sheet_rect[j];
        float opacity = sheet_style[j].y;
        if (opacity <= 0.001)
            continue;
        float radius = sheet_style[j].x;
        float ds = distance_to(q, r, radius);
        float below = max(distance_to(q - float2(0, 4), r, radius), 0);
        float cover = coverage(ds);
        c *= 1.0 - opacity * 0.18 * exp(-below * below / 80.0) * (1.0 - cover);
        if (cover <= 0)
            continue;
        float2 n = normal_of(q, r, radius);
        float curve = saturate(1.0 + ds / 14.0);
        float3 body = frosted(q - n * curve * curve * 10.0);
        body = lerp(body, sheet_tint.rgb, sheet_style[j].z);
        body = lerp(body, line_color.rgb, line_color.a * saturate(1.0 - abs(ds + 0.5) / 0.6));
        c = lerp(c, body, cover * opacity);
    }

    float4 over = overlay.SampleLevel(linear_clamp, q / extent.xy, 0);
    c = over.rgb + c * (1.0 - over.a);

    float4 unit = float4(0, 0, panel.x, panel.y);
    // One hairline edge.
    float edge_ = saturate(1.0 - abs(distance_to(q, unit, panel.z) + 0.5) / 0.6);
    c = lerp(c, line_color.rgb, line_color.a * edge_);

    float alpha = inside + shadow * (1.0 - inside);
    return float4(c * inside, alpha) * panel.w;
}
