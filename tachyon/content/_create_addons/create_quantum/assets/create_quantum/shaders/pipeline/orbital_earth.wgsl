// Smooth value noise sampled on the sphere keeps the seam at 180 degrees
// invisible, including when the pilot changes inclination.
fn earth_hash(p: vec3<f32>) -> f32 {
    let a = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let b = a + dot(a, a.yzx + 33.33);
    return fract((b.x + b.y) * b.z);
}

fn earth_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    let x = vec3<f32>(1.0, 0.0, 0.0);
    let y = x.zxy;
    let z = x.yzx;
    let a = mix(earth_hash(i), earth_hash(i + x), t.x);
    let b = mix(earth_hash(i + y), earth_hash(i + y + x), t.x);
    let c = mix(earth_hash(i + z), earth_hash(i + z + x), t.x);
    let d = mix(earth_hash(i + z + y), earth_hash(i + z + y + x), t.x);
    return mix(mix(a, b, t.y), mix(c, d, t.y), t.z) - 0.5;
}

// Intersect the camera ray with a unit sphere. The carrier plane passes
// through its centre, so projecting the fragment onto the axis gives range.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let v = sin(input.uv.x);
    let h = cos(input.uv.x);
    let axis = vec3<f32>(0.0, v, -h);
    let centre = axis * dot(input.position, axis);
    let ray = normalize(input.position);
    let closest = ray * dot(centre, ray) - centre;
    let disc = 1.0 - dot(closest, closest);
    let aa = max(0.5 * fwidth(disc), 0.00001);
    let limb = max(0.0, 1.0 - abs(disc) * 14.0);
    let sunward = clamp(0.84 - ray.x * 0.85 + ray.y * 0.22, 0.15, 1.0);
    let air = vec3<f32>(0.15, 0.56, 1.0) * sunward;
    if disc < -aa {
        return vec4<f32>(air, input.color.a * limb * limb * 0.78);
    }
    let incidence = sqrt(max(disc, 0.0));
    let normal = closest - ray * incidence;
    let y = clamp(dot(normal, vec3<f32>(0.0, h, v)), -1.0, 1.0);
    let lon = atan2(normal.x, -dot(normal, axis)) - input.uv.y;
    let lat = asin(y);
    let radial = sqrt(max(0.0, 1.0 - y * y));
    let ground = vec3<f32>(sin(lon) * radial, y, cos(lon) * radial);

    // Integer longitudinal frequencies keep the ground track seamless.
    let ridges = sin(32.0 * lon - 24.0 * lat) + 0.45 * sin(77.0 * lon + 61.0 * lat);
    let coast = earth_noise(ground * 22.0) + 0.5 * earth_noise(ground * 65.0)
        + 0.22 * earth_noise(ground * 191.0);
    let continent = 1.35 * coast + sin(5.0 * lon + y) + cos(8.0 * lat - 2.0 * lon)
        + 0.45 * cos(16.0 * lat + 13.0 * lon) + 0.21 * ridges;
    let ocean = mix(vec3<f32>(20.0, 55.0, 95.0), vec3<f32>(44.0, 113.0, 143.0),
        smoothstep(-1.4, 0.55, continent));
    let land = mix(vec3<f32>(65.0, 105.0, 82.0), vec3<f32>(161.0, 145.0, 111.0),
        smoothstep(-0.9, 1.6, ridges + 0.5 * cos(lat * 11.0)));
    let surface = mix(ocean, land, smoothstep(0.47, 0.65, continent));
    let jet = lat * 30.0 + sin(lon * 5.0 + lat * 2.0) * 2.0 + 0.24 * ridges;
    let wind = ground * vec3<f32>(37.0, 69.0, 37.0)
        + vec3<f32>(sin(frame.time * 0.0174533), 0.0, cos(frame.time * 0.0174533));
    let cloud = 1.3 * earth_noise(wind) + 0.7 * earth_noise(wind * 3.7) + sin(jet) + 0.65 * cos(jet * 2.0 + lon * 14.0)
        + 0.41 * sin(lat * 49.0 - lon * 20.0) + 0.15 * sin(jet * 5.0 - 38.0 * lon);
    let ice = smoothstep(0.82, 0.95, abs(y));
    let cover = max(ice, 0.92 * smoothstep(0.05, 1.8, cloud));
    let weather = mix(surface, vec3<f32>(227.0, 234.0, 238.0), cover);
    let haze = pow(1.0 - min(incidence, 1.0), 3.0);
    let day = mix(weather, vec3<f32>(145.0, 202.0, 242.0), haze);
    let sun = dot(ground, vec3<f32>(-0.84, 0.41, 0.33));
    let light = sqrt(max(0.0, sun + 0.08) / 1.08) * smoothstep(-0.08, 0.03, sun);
    let rgb = mix(vec3<f32>(6.0, 11.0, 17.0), day, light);
    let surface_light = pow(rgb / 255.0, vec3<f32>(2.2));
    let edge = smoothstep(-aa, aa, disc);
    return vec4<f32>(mix(surface_light, air, 0.65 * limb * limb),
        input.color.a * max(edge, 0.78 * limb * limb));
}
