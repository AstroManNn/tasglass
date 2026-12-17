struct GlassUniforms {
    resolution: vec2<f32>,
    cursor_uv: vec2<f32>,
    accent_rgb: vec3<f32>,
    corner_radius: f32,
    opacity: f32,
    blur_intensity: f32,
    specular_brightness: f32,
    is_dark: f32,
    time_sec: f32,
    panel_padding: f32,
    _pad0: f32,
    _pad1: f32,
};

@group(0) @binding(0)
var<uniform> u: GlassUniforms;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var out: VertexOut;
    let p = positions[idx];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.resolution;
    let half_res = u.resolution * 0.5;
    let pad = max(u.panel_padding, 0.0);
    let box_half = max(half_res - vec2<f32>(pad, pad), vec2<f32>(1.0, 1.0));
    let radius = min(u.corner_radius, min(box_half.x, box_half.y));

    let p = px - half_res;
    let dist = sd_rounded_box(p, box_half, radius);

    // Soft outer ambient shadow around the floating Liquid Glass capsule
    let shadow_alpha = smoothstep(14.0, -1.0, dist) * 0.24 * (1.0 - step(0.0, -dist));

    if dist > 0.5 {
        return vec4<f32>(0.0, 0.0, 0.0, shadow_alpha);
    }

    let mask = 1.0 - smoothstep(-1.2, 0.5, dist);

    // Normalized gradient along SDF border for Fresnel / edge refraction
    let eps = 1.25;
    let dx = sd_rounded_box(p + vec2<f32>(eps, 0.0), box_half, radius)
           - sd_rounded_box(p - vec2<f32>(eps, 0.0), box_half, radius);
    let dy = sd_rounded_box(p + vec2<f32>(0.0, eps), box_half, radius)
           - sd_rounded_box(p - vec2<f32>(0.0, eps), box_half, radius);
    let grad = normalize(vec2<f32>(dx, dy) + vec2<f32>(1e-5, 1e-5));

    // Directional key light from top-left + subtle cursor caustic reflection
    let key_dir = normalize(vec2<f32>(-0.45, -0.89));
    let rim_band = smoothstep(-18.0, -0.2, dist) * (1.0 - smoothstep(-1.2, 0.2, dist));
    let directional_rim = max(dot(grad, key_dir), 0.0);

    let cursor_px = u.cursor_uv * u.resolution;
    let cursor_dist = length(px - cursor_px);
    let cursor_glow = exp(-cursor_dist * 0.011) * 0.42;

    // Chromatic glass refraction tint near perimeter
    let inner_refraction = smoothstep(-28.0, -1.5, dist);
    let top_sheen = pow(max(1.0 - in.uv.y, 0.0), 2.4) * 0.14;

    let dark_base = vec3<f32>(0.075, 0.092, 0.132);
    let light_base = vec3<f32>(0.935, 0.955, 0.985);
    let base_tint = mix(light_base, dark_base, u.is_dark);

    // Subtle iridescent Liquid Glass accent bleed
    let accent_bleed = u.accent_rgb * (0.085 + 0.06 * inner_refraction + 0.05 * cursor_glow);
    let glass_body = base_tint + accent_bleed + vec3<f32>(top_sheen);

    // Specular edge reflection + micro-prism rim
    let edge_sharp = smoothstep(-2.2, -0.35, dist);
    let specular_color = mix(vec3<f32>(1.0, 1.0, 1.0), u.accent_rgb * 0.35 + vec3<f32>(0.75), 0.22);
    let specular_strength = (
        edge_sharp * (0.34 + 0.58 * directional_rim)
        + rim_band * (0.12 + cursor_glow)
    ) * u.specular_brightness;

    // Micro-noise dither to prevent gradient banding
    let dither = (hash12(px + vec2<f32>(u.time_sec * 17.0, 0.0)) - 0.5) * 0.006;

    let final_rgb = clamp(glass_body + specular_color * specular_strength + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    let alpha_base = mix(0.40, 0.88, clamp(u.opacity, 0.0, 1.0));
    let final_alpha = clamp((alpha_base + specular_strength * 0.22 + u.blur_intensity * 0.05) * mask, 0.0, 0.96);

    return vec4<f32>(final_rgb * final_alpha, final_alpha);
}
