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

struct MaterialUniform {
    base_color_tint: vec4<f32>,
    emissive_color: vec4<f32>,
    uv_scale_roughness_metallic: vec4<f32>,
    normal_shading_flags: vec4<f32>,
    emissive_flags_padding: vec4<f32>,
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

@group(3) @binding(2)
var normal_texture: texture_2d<f32>;

@group(3) @binding(3)
var normal_sampler: sampler;

@group(3) @binding(4)
var orm_texture: texture_2d<f32>;

@group(3) @binding(5)
var orm_sampler: sampler;

@group(3) @binding(6)
var emissive_texture: texture_2d<f32>;

@group(3) @binding(7)
var emissive_sampler: sampler;

@group(3) @binding(8)
var<uniform> material: MaterialUniform;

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

fn compute_world_normal(input: VertexOutput) -> vec3<f32> {
    let base_normal = normalize(input.world_normal);

    let has_normal_texture = material.normal_shading_flags.z > 0.5;
    if !has_normal_texture {
        return base_normal;
    }

    let tangent_space_normal =
        textureSample(normal_texture, normal_sampler, input.uv).xyz * 2.0 - vec3<f32>(1.0, 1.0, 1.0);

    let dp1 = dpdx(input.world_position);
    let dp2 = dpdy(input.world_position);
    let duv1 = dpdx(input.uv);
    let duv2 = dpdy(input.uv);

    let determinant = duv1.x * duv2.y - duv1.y * duv2.x;
    if abs(determinant) < 0.00001 {
        return base_normal;
    }

    let tangent = normalize(dp1 * duv2.y - dp2 * duv1.y);
    let bitangent = normalize(-dp1 * duv2.x + dp2 * duv1.x);

    let tbn = mat3x3<f32>(tangent, bitangent, base_normal);

    let scaled_tangent_normal = normalize(vec3<f32>(
        tangent_space_normal.x * material.normal_shading_flags.x,
        tangent_space_normal.y * material.normal_shading_flags.x,
        tangent_space_normal.z
    ));

    return normalize(tbn * scaled_tangent_normal);
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;

    let world_position = model.model * vec4<f32>(input.position, 1.0);
    let world_normal = normalize((model.model * vec4<f32>(input.normal, 0.0)).xyz);

    output.clip_position = camera.view_projection * world_position;
    output.world_position = world_position.xyz;
    output.world_normal = world_normal;
    output.uv = input.uv * material.uv_scale_roughness_metallic.xy;

    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let base_sample = textureSample(base_texture, base_sampler, input.uv);
    let base_color = base_sample * material.base_color_tint;

    let has_orm_texture = material.normal_shading_flags.w > 0.5;
    let has_emissive_texture = material.emissive_flags_padding.x > 0.5;
    let shading_model = material.normal_shading_flags.y;

    var ao = 1.0;
    var roughness = clamp(material.uv_scale_roughness_metallic.z, 0.04, 1.0);
    var metallic = clamp(material.uv_scale_roughness_metallic.w, 0.0, 1.0);

    if has_orm_texture {
        let orm_sample = textureSample(orm_texture, orm_sampler, input.uv).rgb;
        ao = orm_sample.r;
        roughness = clamp(roughness * orm_sample.g, 0.04, 1.0);
        metallic = clamp(metallic * orm_sample.b, 0.0, 1.0);
    }

    var emissive = material.emissive_color.rgb;
    if has_emissive_texture {
        emissive *= textureSample(emissive_texture, emissive_sampler, input.uv).rgb;
    }

    if shading_model > 0.5 {
        return vec4<f32>(base_color.rgb + emissive, base_color.a);
    }

    let normal = compute_world_normal(input);
    let light_dir = normalize(-light.direction.xyz);
    let view_dir = normalize(camera.camera_position.xyz - input.world_position);
    let half_dir = normalize(light_dir + view_dir);

    let ndotl = max(dot(normal, light_dir), 0.0);
    let ndoth = max(dot(normal, half_dir), 0.0);

    let ambient = base_color.rgb * light.ambient.xyz * ao;

    let diffuse_energy = 1.0 - metallic;
    let diffuse =
        base_color.rgb * diffuse_energy * ndotl * light.color_intensity.xyz * light.color_intensity.w;

    let specular_power = mix(128.0, 4.0, roughness);
    let specular_strength = mix(0.04, 1.0, metallic);
    let specular =
        pow(ndoth, specular_power) * specular_strength * ndotl * light.color_intensity.xyz * light.color_intensity.w;

    let final_rgb = ambient + diffuse + specular + emissive;

    return vec4<f32>(final_rgb, base_color.a);
}