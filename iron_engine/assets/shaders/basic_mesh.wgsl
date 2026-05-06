struct CameraUniform {
    view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
};

struct ModelUniform {
    model: mat4x4<f32>,
};

struct LightUniform {
    direction: vec4<f32>,
    color_intensity: vec4<f32>,
    ambient: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var<uniform> model: ModelUniform;

@group(2) @binding(0)
var<uniform> light: LightUniform;

@group(3) @binding(0)
var base_texture: texture_2d<f32>;

@group(3) @binding(1)
var base_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;

    let world_position = model.model * vec4<f32>(input.position, 1.0);
    let world_normal = normalize((model.model * vec4<f32>(input.normal, 0.0)).xyz);

    output.clip_position = camera.view_projection * world_position;
    output.world_position = world_position.xyz;
    output.world_normal = world_normal;
    output.uv = input.uv;

    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(base_texture, base_sampler, input.uv);

    let light_dir = normalize(-light.direction.xyz);
    let normal = normalize(input.world_normal);

    let ndotl = max(dot(normal, light_dir), 0.0);

    let direct_light = light.color_intensity.xyz * light.color_intensity.w * ndotl;
    let ambient_light = light.ambient.xyz;

    let lighting = ambient_light + direct_light;

    return vec4<f32>(tex_color.rgb * lighting, tex_color.a);
}