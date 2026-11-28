#![allow(dead_code)]

// js constant
pub const CANVAS_ELEMENT_ID: &str = "canvas";

// scene files (.gltf)
pub const GLTF_CORNELL_BOX_PATH: &str = "public/gltf/cornell_box/cornell_box_extended.gltf";
pub const GLTF_TEAPOT_PATH: &str = "public/gltf/teapot_decimated/teapot_decimated.gltf";
#[cfg(debug_assertions)]
pub const GLTF_TORUS_PATH: &str = "private/gltf/torus/torus.gltf";
#[cfg(debug_assertions)]
pub const GLTF_LOGO_PATH: &str = "private/gltf/gltf_logo/scene.gltf";

// .hdr files from Poly Haven (https://polyhaven.com/hdris), without the "_<resolution>.hdr" suffix
pub const HDR_KLOOFENDAL_48D_PARTLY_CLOUDY: &str = "public/hdr/kloofendal_48d_partly_cloudy_puresky";
#[cfg(debug_assertions)]
pub const HDR_STUDIO_SMALL_09: &str = "private/hdr/studio_small_09";
pub const HDR_FIREPLACE: &str = "public/hdr/fireplace";
