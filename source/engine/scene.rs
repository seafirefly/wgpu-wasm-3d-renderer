use crate::engine::constant::{
    GLTF_CORNELL_BOX_PATH, GLTF_TEAPOT_PATH, HDR_FIREPLACE,
    HDR_KLOOFENDAL_48D_PARTLY_CLOUDY,
};
#[cfg(debug_assertions)]
use crate::engine::constant::{GLTF_LOGO_PATH, GLTF_TORUS_PATH, HDR_STUDIO_SMALL_09};
use crate::types::Shared;
use crate::{frontend, rendering};

// Scene world

#[derive(Clone)]
pub struct Scene {
    pub objects: Vec<SceneObject>,
    pub materials: Vec<SceneMaterial>,
    pub batched_objects: Vec<SceneObject>,
    pub parameters: SceneParameter,
    pub emissive_lights: Vec<crate::engine::emissive_light::EmissiveLight>,
}

// Scene obects

#[derive(Clone, Default)]
pub struct SceneObject {
    pub _name: Option<std::string::String>,
    pub index: u32,
    pub parent_index: Option<u32>,
    pub child_index: Vec<u32>,
    pub world_transform: [[f32; 4]; 4],
    pub source_mesh: Option<Shared<rendering::common::Mesh>>,
    pub _shading_type: u8,
    pub mesh_rendering_resource: Option<Shared<rendering::webgpu::WebGPUMeshRenderingResource>>,
}

impl SceneObject {
    /// Emissive radiance of the object's material. Black when the object has no mesh or material.
    pub fn emissive_factor(&self, materials: &[SceneMaterial]) -> [f32; 4] {
        let material_index = self
            .source_mesh
            .as_ref()
            .and_then(|mesh| mesh.borrow().material);
        let emissive = material_index
            .and_then(|index| materials.get(index as usize))
            .map(|material| material.emissive_factor)
            .unwrap_or([0.0; 3]);
        [emissive[0], emissive[1], emissive[2], 0.0]
    }

    /// Material id written to the GBuffer (8 bits). Indexes `SceneMaterial`s; objects without a
    /// material, or with an index beyond the GBuffer range, get `GBUFFER_MATERIAL_ID_NONE`.
    pub fn gbuffer_material_id(&self) -> u32 {
        self.source_mesh
            .as_ref()
            .and_then(|mesh| mesh.borrow().material)
            .map(|index| index as usize)
            .filter(|&index| index < GBUFFER_MATERIAL_ID_NONE as usize)
            .map_or(GBUFFER_MATERIAL_ID_NONE, |index| index as u32)
    }
}

/// Material ids are stored in the 8-bit GBuffer channel; the last value marks "no material".
pub const GBUFFER_MATERIAL_ID_NONE: u32 = 255;
/// Number of entries in the per-material storage buffer read by the deferred lighting pass.
pub const GBUFFER_MATERIAL_CAPACITY: usize = 256;

#[derive(Clone, Default)]
pub struct SceneMaterial {
    pub _name: Option<std::string::String>,
    pub base_color_texture: Vec<u8>,
    pub base_color_texture_size: [u32; 2],
    pub base_color_texture_address_modes: [u8; 2],
    pub base_color_texture_filters: [u8; 3],

    pub normal_texture: Vec<u8>,
    pub normal_texture_size: [u32; 2],
    pub metallic_roughness_texture: Vec<u8>,
    pub metallic_roughness_texture_size: [u32; 2],

    // emissive radiance (emissiveFactor * emissiveStrength)
    pub emissive_factor: [f32; 3],

    // KHR_materials_clearcoat factors
    pub clearcoat_factor: f32,
    pub clearcoat_roughness_factor: f32,
}

// Scene parameters

#[derive(Clone)]
pub struct SceneParameter {
    // camera
    pub eye_location: glam::Vec3,
    pub eye_direction: glam::Vec3,
    // vertical field of view in degrees
    pub fov_y_degrees: f32,
    // light
    pub light_parameters: SceneLightParameter,
    // scene model
    pub scene_model: SceneModel,
    pub requested_scene_model: Option<SceneModel>,
    // rendering config
    pub scene_shading_type: ShadingType,
    pub forward_debug_type: u8,
    pub deferred_debug_type: u8,
    pub background_color: [f32; 4],
    // sky box
    pub is_use_sky_box: bool,
    pub sky_box_type: SkyBoxType,
    pub requested_sky_box_type: Option<SkyBoxType>,
    pub sky_box_resolution: SkyBoxResolution,
    pub requested_sky_box_resolution: Option<SkyBoxResolution>,
    pub is_use_environment_map: bool,
    // environment pass: diffuse / specular environment lighting (with SSR) applied after the deferred lighting
    pub is_use_environment_pass: bool,
    pub is_use_ssr: bool,
    pub is_use_ibl_diffuse: bool,
    pub is_use_ibl_specular: bool,
    // screen space diffuse indirect light (SSGI) and ambient occlusion, added in the lighting pass
    pub is_use_diffuse_indirect: bool,
    // maximum screen space trace distance in world units
    pub diffuse_indirect_max_distance: f32,
    pub diffuse_indirect_intensity: f32,
    // 0: no occlusion, 1: full screen space ambient occlusion
    pub ambient_occlusion_strength: f32,
    // 0: off, 1: irradiance map, 2..=6: prefilter map mip 0..=4
    pub ibl_debug_type: u8,
    // postprocess
    pub is_use_dof: bool,
    pub dof_focus_distance: f32,
    pub dof_aperture: f32,
    pub is_use_bloom: bool,
    pub bloom_threshold: f32,
    pub is_use_composite: bool,
    pub tone_mapping_type: ToneMappingType,
    pub is_use_gamma_correction: bool,
    pub composite_exposure: f32,
    pub composite_saturation: f32,
    pub composite_highlight_rolloff: f32,
    pub composite_white_point: f32,
    pub composite_view_transform: CompositeViewTransform,
    pub composite_use_dither: bool,
    // overlay
    pub is_use_grid: bool,
    // other config
    pub is_first_update: bool,
    pub is_convert_y_to_z: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum SceneModel {
    CornellBox,
    #[default]
    Teapot,
    #[cfg(debug_assertions)]
    Torus,
    #[cfg(debug_assertions)]
    GltfLogo,
}

impl SceneModel {
    pub fn path(self) -> &'static str {
        match self {
            #[cfg(debug_assertions)]
            SceneModel::Torus => GLTF_TORUS_PATH,
            SceneModel::CornellBox => GLTF_CORNELL_BOX_PATH,
            SceneModel::Teapot => GLTF_TEAPOT_PATH,
            #[cfg(debug_assertions)]
            SceneModel::GltfLogo => GLTF_LOGO_PATH,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum SkyBoxType {
    Kloofendal48dPartlyCloudy,
    #[cfg(debug_assertions)]
    StudioSmall09,
    #[default]
    Fireplace,
}

impl SkyBoxType {
    pub fn path(self, resolution: SkyBoxResolution) -> String {
        let stem = match self {
            SkyBoxType::Kloofendal48dPartlyCloudy => HDR_KLOOFENDAL_48D_PARTLY_CLOUDY,
            #[cfg(debug_assertions)]
            SkyBoxType::StudioSmall09 => HDR_STUDIO_SMALL_09,
            SkyBoxType::Fireplace => HDR_FIREPLACE,
        };
        #[cfg(debug_assertions)]
        let stem = if resolution != SkyBoxResolution::R1k {
            stem.replacen("public/hdr", "private/hdr", 1)
        } else {
            stem.to_string()
        };
        #[cfg(not(debug_assertions))]
        let stem = stem.to_string();
        format!("{}_{}.hdr", stem, resolution.suffix())
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum SkyBoxResolution {
    #[default]
    R1k,
    #[cfg(debug_assertions)]
    R2k,
    #[cfg(debug_assertions)]
    R4k,
}

impl SkyBoxResolution {
    pub fn suffix(self) -> &'static str {
        match self {
            SkyBoxResolution::R1k => "1k",
            #[cfg(debug_assertions)]
            SkyBoxResolution::R2k => "2k",
            #[cfg(debug_assertions)]
            SkyBoxResolution::R4k => "4k",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum ToneMappingType {
    Off,
    Aces,
    Filmic,
    #[default]
    Agx,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum CompositeViewTransform {
    #[default]
    Standard,
    Agx,
    Filmic,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum ShadingType {
    #[default]
    Forward,
    Deferred,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct SceneLightParameter{
    pub directional_light_angle: [f32; 3],
    pub directional_light_intensity: f32,
    pub ambient_light_color: [f32; 4],
}

// Camera pose read from a glTF file, in render space (Z-up)
#[derive(Clone, Copy, PartialEq)]
pub struct SceneCameraParameter {
    pub eye_location: glam::Vec3,
    pub eye_direction: glam::Vec3,
    pub fov_y_degrees: f32,
}

// Initializer

impl Scene {
    pub fn new() -> Self {
        Self {
            objects: [].to_vec(),
            batched_objects: [].to_vec(),
            materials: [].to_vec(),
            parameters: SceneParameter::new(),
            emissive_lights: Vec::new(),
        }
    }
}

impl SceneParameter {
    pub fn new() -> Self {
        Self {
            // camera
            eye_location: glam::Vec3 {
                x: 12.0,
                y: 0.0,
                z: 3.0,
            },
            eye_direction: glam::Vec3 {
                x: -12.0,
                y: 0.0,
                z: 0.0,
            },
            fov_y_degrees: 60.0,
            // light
            light_parameters: SceneLightParameter {
                directional_light_angle: [-0.5, -1.0, -1.0],
                directional_light_intensity: 0.0,
                ambient_light_color: [0.2, 0.2, 0.2, 0.05],
            },
            // scene model
            scene_model: SceneModel::default(),
            requested_scene_model: None,
            // rendering
            scene_shading_type: ShadingType::Deferred,
            forward_debug_type: 0,
            deferred_debug_type: 0,
            background_color: [0.0, 0.0, 0.0, 1.0],
            // sky box
            is_use_sky_box: true,
            sky_box_type: SkyBoxType::default(),
            requested_sky_box_type: None,
            sky_box_resolution: SkyBoxResolution::default(),
            requested_sky_box_resolution: None,
            is_use_environment_map: true,
            is_use_environment_pass: true,
            is_use_ssr: true,
            is_use_diffuse_indirect: true,
            diffuse_indirect_max_distance: 5.0,
            diffuse_indirect_intensity: 1.0,
            ambient_occlusion_strength: 1.0,
            is_use_ibl_diffuse: true,
            is_use_ibl_specular: true,
            ibl_debug_type: 0,
            is_use_dof: false,
            dof_focus_distance: 8.0,
            dof_aperture: 0.02,
            is_use_bloom: false,
            bloom_threshold: 1.5,
            is_use_composite: true,
            tone_mapping_type: ToneMappingType::Off,
            is_use_gamma_correction: true,
            composite_exposure: 0.0,
            composite_saturation: 1.0,
            composite_highlight_rolloff: 0.25,
            composite_white_point: 1.0,
            composite_view_transform: CompositeViewTransform::Agx,
            composite_use_dither: true,
            // overlay
            is_use_grid: true,
            // other config
            is_first_update: false,
            is_convert_y_to_z: true,
        }
    }
}

// Scene utilities

#[allow(dead_code)]
pub fn batch_objects(scene: &Shared<Scene>) {
    scene.borrow_mut().batched_objects = [].to_vec();

    let mut batch_map: std::collections::HashMap<u32, rendering::common::Mesh> =
        std::collections::HashMap::with_capacity(scene.borrow().objects.len());

    for object in scene.borrow().objects.iter() {
        if object.source_mesh.is_some() {
            let source_mesh: &Shared<rendering::common::Mesh> =
                object.source_mesh.as_ref().unwrap();
            let material_option: Option<u32> = source_mesh.borrow().material;
            if material_option.is_some() {
                let material: &u32 = material_option.as_ref().unwrap();
                // init
                if batch_map.get(material).is_none() {
                    batch_map.insert(*material, rendering::common::Mesh::default());
                }
                // batch
                let batched_mesh = batch_map.get_mut(material).unwrap();
                let mut source_vertices = source_mesh.borrow().vertices.clone();
                let indices_offset = batched_mesh.vertices.len() as u32;
                let trans_matrix = glam::Mat4::from_cols_array_2d(&object.world_transform);
                let rotation_matrix =
                    glam::Mat3::from_quat(trans_matrix.to_scale_rotation_translation().1);
                for i in 0..source_vertices.len() {
                    let vert = glam::Vec4::from_array(source_vertices[i]._pos);
                    let transed_vert = trans_matrix.mul_vec4(vert);
                    source_vertices[i]._pos = transed_vert.to_array();
                    let norm = glam::Vec3::new(
                        source_vertices[i]._normal[0],
                        source_vertices[i]._normal[1],
                        source_vertices[i]._normal[2],
                    );
                    let transed_norm = rotation_matrix.mul_vec3(norm).normalize_or_zero();
                    source_vertices[i]._normal = transed_norm.to_array();

                    let tangent = glam::Vec3::new(
                        source_vertices[i]._tangent[0],
                        source_vertices[i]._tangent[1],
                        source_vertices[i]._tangent[2],
                    );
                    let transed_tangent = rotation_matrix.mul_vec3(tangent).normalize_or_zero();
                    source_vertices[i]._tangent[0] = transed_tangent.x;
                    source_vertices[i]._tangent[1] = transed_tangent.y;
                    source_vertices[i]._tangent[2] = transed_tangent.z;
                }
                batched_mesh.vertices.append(&mut source_vertices);

                let mut source_indices = source_mesh.borrow().indices.clone();
                for index in source_indices.iter_mut() {
                    *index += indices_offset;
                }
                batched_mesh.indices.append(&mut source_indices);
                batched_mesh.material = Some(*material);
            } else {
                // no material not create batched mesh
            }
        }
    }

    for batch_pair in batch_map {
        let batched_object = SceneObject {
            _name: Some("batched".to_string()),
            _shading_type: 44,
            world_transform: glam::Mat4::IDENTITY.to_cols_array_2d(),
            source_mesh: Some(std::rc::Rc::new(std::cell::RefCell::new(batch_pair.1))),
            index: batch_pair.0,
            ..Default::default()
        };
        scene.borrow_mut().batched_objects.push(batched_object);
    }
}

pub fn update_camera_control(
    scene: &Shared<Scene>,
    in_control_event: &Shared<frontend::event_listener::ControlResponseJs>,
) {
    let mut scene_value = scene.borrow_mut();
    let mut eye: glam::Vec3 = scene_value.parameters.eye_location;
    let mut direction: glam::Vec3 = scene_value.parameters.eye_direction;

    let mut control_event_js = in_control_event.borrow_mut();

    // Calculate eye direction (rotation)
    let on_left_click: bool = control_event_js.on_left_click;
    let on_right_click: bool = control_event_js.on_right_click;
    if on_right_click || on_left_click {
        let rotate_x_mat =
            glam::Mat3::from_rotation_z(-1.0 * control_event_js.movement_x as f32 * 0.005);
        direction = rotate_x_mat.mul_vec3(direction);

        let y_axis = glam::vec3(direction.x, direction.y, direction.z)
            .cross(glam::vec3(0.0, 0.0, 1.0))
            .normalize();
        let rotate_y_quat =
            glam::Quat::from_axis_angle(y_axis, -1.0 * control_event_js.movement_y as f32 * 0.005);
        direction = rotate_y_quat.mul_vec3(direction);
    }

    // Calculate eye location
    let on_wheel = control_event_js.on_wheel;
    let on_w = control_event_js.on_w;
    let on_s = control_event_js.on_s;
    let on_a = control_event_js.on_a;
    let on_d = control_event_js.on_d;
    if on_wheel {
        eye += -1.0 * direction.normalize() * control_event_js.wheel_delta_y as f32 * 0.005;
    }
    if on_w {
        eye += direction.normalize() * 0.05;
    }
    if on_s {
        eye -= direction.normalize() * 0.05;
    }
    if on_a {
        eye -= direction.normalize().cross(glam::Vec3::Z).normalize() * 0.05;
    }
    if on_d {
        eye += direction.normalize().cross(glam::Vec3::Z).normalize() * 0.05;
    }

    // Update
    scene_value.parameters.eye_location = eye;
    scene_value.parameters.eye_direction = direction;

    // Event context initialize
    control_event_js.on_left_click = false;
    control_event_js.on_right_click = false;
    control_event_js.on_wheel = false;
}
