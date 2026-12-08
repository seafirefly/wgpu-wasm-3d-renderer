use crate::engine;
use crate::engine::emissive_light;
use crate::rendering::common;
use crate::rendering::webgpu::deferred_shading::get_canvas_size;
use crate::rendering::webgpu::gpu_profiler::GpuPassGroup;
use crate::rendering::webgpu::{WebGPUInterface, WebGPUUniqueResources, WEBGPU_CULL_MODE};

pub const SHADOW_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const CAMERA_NEAR: f32 = 0.01;
pub const CAMERA_FAR: f32 = 100.0;
// Must match SHADOW_CASCADE_COUNT in pbr_common.wgsl
pub const DIRECTIONAL_CASCADE_COUNT: usize = 3;
pub const DIRECTIONAL_CASCADE_MAP_SIZE: u32 = 4096;
// cascade view-projections, split distances (xyz, w unused) and camera forward (xyz, w unused)
pub const DIRECTIONAL_CASCADE_UNIFORM_FLOATS: usize = 16 * DIRECTIONAL_CASCADE_COUNT + 8;
const DIRECTIONAL_CASCADE_SPLIT_LAMBDA: f32 = 0.5;
const DIRECTIONAL_LIGHT_NEAR: f32 = 0.01;
// Distance the light is placed in front of each cascade so casters between the light and the scene are included
const DIRECTIONAL_LIGHT_CASTER_MARGIN: f32 = 100.0;

pub struct WebGPUShadowResource {
    pub _shadow_texture: wgpu::Texture,
    pub shadow_array_view: wgpu::TextureView,
    pub cascade_layer_views: Vec<wgpu::TextureView>,
    pub shadow_sampler: wgpu::Sampler,
    pub render_pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub cascade_view_projections: [glam::Mat4; DIRECTIONAL_CASCADE_COUNT],
    pub cascade_uniform_values: [f32; DIRECTIONAL_CASCADE_UNIFORM_FLOATS],
    // emissive light shadow maps: one layer per light
    pub _point_shadow_texture: wgpu::Texture,
    pub point_shadow_array_view: wgpu::TextureView,
    pub point_shadow_layer_views: Vec<wgpu::TextureView>,
    // [light][object] model matrix uniforms, rebuilt when the object count changes
    pub point_object_uniforms: Vec<Vec<(wgpu::Buffer, wgpu::BindGroup)>>,
}

pub fn shadow_pass(
    interface: &WebGPUInterface,
    scene: &engine::scene::Scene,
    command_encoder: &mut wgpu::CommandEncoder,
    global_resources: &mut WebGPUUniqueResources,
) {
    let _cpu = interface.gpu_profiler.cpu_scope(GpuPassGroup::Shadow);
    if global_resources.shadow_resource.is_none() {
        global_resources.shadow_resource = Some(create_shadow_resource(interface));
    }

    let shadow_resource = global_resources.shadow_resource.as_mut().unwrap();
    if scene.parameters.light_parameters.directional_light_intensity <= 0.0 {
        return;
    }
    let (canvas_width, canvas_height) = get_canvas_size();
    let aspect_ratio = canvas_width as f32 / canvas_height as f32;
    let (cascade_view_projections, split_distances) = compute_cascades(scene, aspect_ratio);
    let camera_forward = scene.parameters.eye_direction.normalize_or_zero();
    shadow_resource.cascade_view_projections = cascade_view_projections;
    shadow_resource.cascade_uniform_values = build_cascade_uniform_values(
        &cascade_view_projections,
        &split_distances,
        camera_forward,
    );
    let shadow_resource = &*shadow_resource;

    for cascade_index in 0..DIRECTIONAL_CASCADE_COUNT {
        // the GPU profiler records one pass group per timestamped pass, so only the first cascade is timed
        let timestamp_writes = if cascade_index == 0 {
            interface.gpu_profiler.timestamp_writes(GpuPassGroup::Shadow)
        } else {
            None
        };

        let mut shadow_render_pass = command_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Directional shadow pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &shadow_resource.cascade_layer_views[cascade_index],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
        });

        shadow_render_pass.set_pipeline(&shadow_resource.render_pipeline);

        for object in scene.objects.iter() {
            if object.mesh_rendering_resource.is_none() || object.source_mesh.is_none() {
                continue;
            }

            update_shadow_mesh_resource(interface, object, shadow_resource, cascade_index);

            let rendering_resource = object.mesh_rendering_resource.as_ref().unwrap().borrow();
            let (_, cascade_bind_group) = &rendering_resource.shadow_cascade_bindings[cascade_index];
            shadow_render_pass.set_bind_group(0, cascade_bind_group, &[]);
            shadow_render_pass.set_index_buffer(
                rendering_resource.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            shadow_render_pass.set_vertex_buffer(0, rendering_resource.vertex_buffer.slice(..));
            shadow_render_pass.draw_indexed(0..rendering_resource.index_count, 0, 0..1);
        }
    }
}

fn create_shadow_resource(interface: &WebGPUInterface) -> WebGPUShadowResource {
    let shader = interface
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Directional Shadow Shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../../shader/shadow.wgsl"
            ))),
        });

    let shadow_texture = interface.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Directional Shadow Texture"),
        size: wgpu::Extent3d {
            width: DIRECTIONAL_CASCADE_MAP_SIZE,
            height: DIRECTIONAL_CASCADE_MAP_SIZE,
            depth_or_array_layers: DIRECTIONAL_CASCADE_COUNT as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SHADOW_DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let shadow_array_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let cascade_layer_views = (0..DIRECTIONAL_CASCADE_COUNT as u32)
        .map(|layer| {
            shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        })
        .collect();

    let shadow_sampler = interface.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Directional Shadow Sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        compare: Some(wgpu::CompareFunction::LessEqual),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });

    let bind_group_layout = interface
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Directional Shadow Object Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

    let vertex_buffers: [wgpu::VertexBufferLayout<'_>; 1] = [wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<common::Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 0,
            shader_location: 0,
        }],
    }];

    let pipeline_layout = interface
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Directional Shadow Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

    let render_pipeline = interface
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Directional Shadow Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(common::VS_ENTRY_POINT),
                compilation_options: Default::default(),
                buffers: &vertex_buffers,
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(WEBGPU_CULL_MODE),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SHADOW_DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

    let point_shadow_texture = interface.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Emissive Shadow Texture"),
        size: wgpu::Extent3d {
            width: emissive_light::POINT_SHADOW_MAP_SIZE,
            height: emissive_light::POINT_SHADOW_MAP_SIZE,
            depth_or_array_layers: emissive_light::MAX_EMISSIVE_LIGHTS as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SHADOW_DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let point_shadow_array_view = point_shadow_texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let point_shadow_layer_views = (0..emissive_light::MAX_EMISSIVE_LIGHTS as u32)
        .map(|layer| {
            point_shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        })
        .collect();

    WebGPUShadowResource {
        _shadow_texture: shadow_texture,
        shadow_array_view,
        cascade_layer_views,
        shadow_sampler,
        render_pipeline,
        bind_group_layout,
        cascade_view_projections: [glam::Mat4::IDENTITY; DIRECTIONAL_CASCADE_COUNT],
        cascade_uniform_values: [0.0; DIRECTIONAL_CASCADE_UNIFORM_FLOATS],
        _point_shadow_texture: point_shadow_texture,
        point_shadow_array_view,
        point_shadow_layer_views,
        point_object_uniforms: Vec::new(),
    }
}

/// Renders the scene from each emissive light into its shadow map layer.
pub fn point_shadow_pass(
    interface: &WebGPUInterface,
    scene: &engine::scene::Scene,
    command_encoder: &mut wgpu::CommandEncoder,
    global_resources: &mut WebGPUUniqueResources,
) {
    if scene.emissive_lights.is_empty() {
        return;
    }
    let _cpu = interface.gpu_profiler.cpu_scope(GpuPassGroup::Shadow);
    if global_resources.shadow_resource.is_none() {
        global_resources.shadow_resource = Some(create_shadow_resource(interface));
    }

    let shadow_resource = global_resources.shadow_resource.as_mut().unwrap();
    let needs_rebuild = shadow_resource
        .point_object_uniforms
        .first()
        .map_or(true, |objects| objects.len() != scene.objects.len());
    if needs_rebuild {
        shadow_resource.point_object_uniforms = (0..emissive_light::MAX_EMISSIVE_LIGHTS)
            .map(|_| {
                scene
                    .objects
                    .iter()
                    .map(|_| {
                        let buffer = interface.device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("Emissive Shadow Uniform Buffer"),
                            size: (std::mem::size_of::<[f32; 16]>() * 2) as u64,
                            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        let bind_group =
                            interface.device.create_bind_group(&wgpu::BindGroupDescriptor {
                                label: Some("Emissive Shadow Bind Group"),
                                layout: &shadow_resource.bind_group_layout,
                                entries: &[wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: buffer.as_entire_binding(),
                                }],
                            });
                        (buffer, bind_group)
                    })
                    .collect()
            })
            .collect();
    }
    let shadow_resource = &*shadow_resource;

    let model_matrices: Vec<glam::Mat4> = scene
        .objects
        .iter()
        .map(|object| {
            let model = glam::Mat4::from_cols_array_2d(&object.world_transform);
            glam::Mat4::from_axis_angle(glam::Vec3::X, std::f32::consts::PI / 2.0) * model
        })
        .collect();

    for (light_index, light) in scene.emissive_lights.iter().enumerate() {
        let light_view_projection = emissive_light::point_light_view_projection(light);

        for (object_index, object) in scene.objects.iter().enumerate() {
            if object.mesh_rendering_resource.is_none() {
                continue;
            }
            let (buffer, _) = &shadow_resource.point_object_uniforms[light_index][object_index];
            let mut uniform_total = model_matrices[object_index].to_cols_array().to_vec();
            uniform_total.extend_from_slice(&light_view_projection.to_cols_array());
            interface
                .queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(uniform_total.as_slice()));
        }

        let mut shadow_render_pass = command_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Emissive shadow pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &shadow_resource.point_shadow_layer_views[light_index],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        shadow_render_pass.set_pipeline(&shadow_resource.render_pipeline);
        for (object_index, object) in scene.objects.iter().enumerate() {
            let Some(mesh_resource) = object.mesh_rendering_resource.as_ref() else {
                continue;
            };
            let (_, bind_group) = &shadow_resource.point_object_uniforms[light_index][object_index];
            let mesh = mesh_resource.borrow();
            shadow_render_pass.set_bind_group(0, bind_group, &[]);
            shadow_render_pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            shadow_render_pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            shadow_render_pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
    }
}

fn update_shadow_mesh_resource(
    interface: &WebGPUInterface,
    object: &engine::scene::SceneObject,
    shadow_resource: &WebGPUShadowResource,
    cascade_index: usize,
) {
    let mesh_resource = object.mesh_rendering_resource.as_ref().unwrap();

    let needs_init = mesh_resource.borrow().shadow_cascade_bindings.is_empty();

    if needs_init {
        let cascade_bindings: Vec<(wgpu::Buffer, wgpu::BindGroup)> = (0..DIRECTIONAL_CASCADE_COUNT)
            .map(|_| {
                let uniform_buffer = interface.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Directional Shadow Uniform Buffer"),
                    size: (std::mem::size_of::<[f32; 16]>() * 2) as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });

                let bind_group = interface.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Directional Shadow Bind Group"),
                    layout: &shadow_resource.bind_group_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform_buffer.as_entire_binding(),
                    }],
                });

                (uniform_buffer, bind_group)
            })
            .collect();

        mesh_resource.borrow_mut().shadow_cascade_bindings = cascade_bindings;
    }

    let y_to_z_mat = glam::Mat4::from_axis_angle(glam::Vec3::X, std::f32::consts::PI / 2.0);
    let model_matrix = y_to_z_mat * glam::Mat4::from_cols_array_2d(&object.world_transform);

    let mut uniform_total = model_matrix.to_cols_array().to_vec();
    uniform_total.extend_from_slice(
        &shadow_resource.cascade_view_projections[cascade_index].to_cols_array(),
    );

    let rendering_resource = mesh_resource.borrow();
    let (uniform_buffer, _) = &rendering_resource.shadow_cascade_bindings[cascade_index];
    interface.queue.write_buffer(
        uniform_buffer,
        0,
        bytemuck::cast_slice(uniform_total.as_slice()),
    );
}

fn cascade_split_distances() -> [f32; DIRECTIONAL_CASCADE_COUNT] {
    let mut splits = [0.0; DIRECTIONAL_CASCADE_COUNT];
    for (index, split) in splits.iter_mut().enumerate() {
        let ratio = (index + 1) as f32 / DIRECTIONAL_CASCADE_COUNT as f32;
        let logarithmic = CAMERA_NEAR * (CAMERA_FAR / CAMERA_NEAR).powf(ratio);
        let uniform = CAMERA_NEAR + (CAMERA_FAR - CAMERA_NEAR) * ratio;
        *split = DIRECTIONAL_CASCADE_SPLIT_LAMBDA * logarithmic
            + (1.0 - DIRECTIONAL_CASCADE_SPLIT_LAMBDA) * uniform;
    }
    splits
}

// Each cascade is fitted to a bounding sphere of its frustum slice. The sphere only depends on the
// camera's orientation and slice range, and the light box is snapped to the texel grid, so the shadow edges stay
// still while the camera translates.
fn compute_cascades(
    scene: &engine::scene::Scene,
    aspect_ratio: f32,
) -> (
    [glam::Mat4; DIRECTIONAL_CASCADE_COUNT],
    [f32; DIRECTIONAL_CASCADE_COUNT],
) {
    let eye = scene.parameters.eye_location;
    let camera_forward = scene.parameters.eye_direction.normalize_or_zero();
    let view_matrix = glam::Mat4::look_to_rh(eye, camera_forward, glam::Vec3::Z);
    let fov_y = scene.parameters.fov_y_degrees.to_radians();

    let mut light_direction =
        glam::Vec3::from_array(scene.parameters.light_parameters.directional_light_angle)
            .normalize_or_zero();
    if light_direction.length_squared() <= 0.000001 {
        light_direction = glam::Vec3::new(-0.5, -1.0, -1.0).normalize();
    }
    let light_up = if light_direction.dot(glam::Vec3::Z).abs() > 0.95 {
        glam::Vec3::Y
    } else {
        glam::Vec3::Z
    };

    let split_distances = cascade_split_distances();
    let mut view_projections = [glam::Mat4::IDENTITY; DIRECTIONAL_CASCADE_COUNT];
    let mut slice_near = CAMERA_NEAR;
    for (cascade_index, &slice_far) in split_distances.iter().enumerate() {
        let slice_projection = glam::Mat4::perspective_rh(fov_y, aspect_ratio, slice_near, slice_far);
        let inverse_slice = (slice_projection * view_matrix).inverse();

        let mut corners = [glam::Vec3::ZERO; 8];
        let mut corner_index = 0;
        for x in [-1.0f32, 1.0] {
            for y in [-1.0f32, 1.0] {
                for z in [0.0f32, 1.0] {
                    let corner = inverse_slice * glam::Vec4::new(x, y, z, 1.0);
                    corners[corner_index] = corner.truncate() / corner.w;
                    corner_index += 1;
                }
            }
        }

        let center = corners.iter().copied().sum::<glam::Vec3>() / corners.len() as f32;
        let radius = corners
            .iter()
            .map(|corner| corner.distance(center))
            .fold(0.0, f32::max);
        // quantized so the box size only changes in steps
        let radius = (radius * 16.0).ceil() / 16.0;

        let light_position =
            center - light_direction * (radius + DIRECTIONAL_LIGHT_CASTER_MARGIN);
        let light_view = glam::Mat4::look_at_rh(light_position, center, light_up);

        let texel_size = 2.0 * radius / DIRECTIONAL_CASCADE_MAP_SIZE as f32;
        let center_light = light_view.transform_point3(center);
        let snapped_x = (center_light.x / texel_size).round() * texel_size;
        let snapped_y = (center_light.y / texel_size).round() * texel_size;
        let light_projection = glam::Mat4::orthographic_rh(
            snapped_x - radius,
            snapped_x + radius,
            snapped_y - radius,
            snapped_y + radius,
            DIRECTIONAL_LIGHT_NEAR,
            -center_light.z + radius,
        );

        view_projections[cascade_index] = light_projection * light_view;
        slice_near = slice_far;
    }

    (view_projections, split_distances)
}

// Layout must match `cascade_view_projection`, `cascade_splits` and `cascade_camera_forward` in the PBR shaders.
fn build_cascade_uniform_values(
    view_projections: &[glam::Mat4; DIRECTIONAL_CASCADE_COUNT],
    split_distances: &[f32; DIRECTIONAL_CASCADE_COUNT],
    camera_forward: glam::Vec3,
) -> [f32; DIRECTIONAL_CASCADE_UNIFORM_FLOATS] {
    let mut values = [0.0; DIRECTIONAL_CASCADE_UNIFORM_FLOATS];
    for (index, view_projection) in view_projections.iter().enumerate() {
        values[index * 16..(index + 1) * 16].copy_from_slice(&view_projection.to_cols_array());
    }
    let splits_offset = 16 * DIRECTIONAL_CASCADE_COUNT;
    values[splits_offset..splits_offset + DIRECTIONAL_CASCADE_COUNT]
        .copy_from_slice(split_distances);
    let forward_offset = splits_offset + 4;
    values[forward_offset..forward_offset + 3].copy_from_slice(&camera_forward.to_array());
    values
}



