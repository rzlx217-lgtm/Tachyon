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
    if disc < -aa {
        return vec4<f32>(0.0);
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
    let continent = sin(5.0 * lon + y) + cos(8.0 * lat - 2.0 * lon)
        + 0.45 * cos(16.0 * lat + 13.0 * lon) + 0.21 * ridges;
    let ocean = mix(vec3<f32>(20.0, 55.0, 95.0), vec3<f32>(44.0, 113.0, 143.0),
        smoothstep(-1.4, 0.55, continent));
    let land = mix(vec3<f32>(65.0, 105.0, 82.0), vec3<f32>(161.0, 145.0, 111.0),
        smoothstep(-0.9, 1.6, ridges + 0.5 * cos(lat * 11.0)));
    let surface = mix(ocean, land, smoothstep(0.47, 0.65, continent));
    let jet = lat * 30.0 + sin(lon * 5.0 + lat * 2.0) * 2.0 + 0.24 * ridges;
    let cloud = sin(jet) + 0.65 * cos(jet * 2.0 + lon * 14.0)
        + 0.41 * sin(lat * 49.0 - lon * 20.0) + 0.15 * sin(jet * 5.0 - 38.0 * lon);
    let ice = smoothstep(0.82, 0.95, abs(y));
    let cover = max(ice, 0.92 * smoothstep(0.05, 1.8, cloud));
    let weather = mix(surface, vec3<f32>(227.0, 234.0, 238.0), cover);
    let haze = pow(1.0 - min(incidence, 1.0), 3.0);
    let day = mix(weather, vec3<f32>(145.0, 202.0, 242.0), haze);
    let sun = dot(ground, vec3<f32>(-0.84, 0.41, 0.33));
    let light = sqrt(max(0.0, sun));
    let rgb = mix(vec3<f32>(6.0, 11.0, 17.0), day, light);
    return vec4<f32>(pow(rgb / 255.0, vec3<f32>(2.2)), smoothstep(-aa, aa, disc));
}
