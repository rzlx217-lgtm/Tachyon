// The tint's alpha drives stress. Only the sprite determines coverage.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let coil = pipeline_texture(input.uv);
    return vec4<f32>(mix(coil.rgb, input.color.rgb, input.color.a), coil.a);
}
