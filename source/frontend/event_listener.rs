use crate::engine::constant;
use crate::types::Shared;

use wasm_bindgen::JsCast;

#[derive(Clone, Copy, Default)]
pub struct ControlResponseJs {
    pub movement_x: f64,
    pub movement_y: f64,
    pub on_left_click: bool,
    pub on_right_click: bool,
    pub wheel_delta_y: f64,
    pub on_wheel: bool,
    pub on_shift: bool,
    pub on_w: bool,
    pub on_a: bool,
    pub on_s: bool,
    pub on_d: bool,
    pub touch_x: i32,
    pub touch_y: i32,
    pub pinch_distance: f64,
}

const PINCH_ZOOM_FACTOR: f64 = 2.0;
const TOUCH_DRAG_SENSITIVITY: f64 = 0.5;

fn touch_point(touches: &web_sys::TouchList, index: u32) -> Option<(i32, i32)> {
    touches
        .item(index)
        .map(|touch| (touch.client_x(), touch.client_y()))
}

fn pinch_distance(touches: &web_sys::TouchList) -> f64 {
    match (touch_point(touches, 0), touch_point(touches, 1)) {
        (Some((x0, y0)), Some((x1, y1))) => f64::hypot((x1 - x0) as f64, (y1 - y0) as f64),
        _ => 0.0,
    }
}

pub fn add_event_listener_control(event_response: &Shared<ControlResponseJs>) {
    let canvas: web_sys::Element = gloo::utils::document()
        .get_element_by_id(constant::CANVAS_ELEMENT_ID)
        .unwrap();
    let canvas: web_sys::HtmlCanvasElement = canvas.dyn_into().unwrap();

    let window: web_sys::Window = web_sys::window().unwrap();

    let response_clone_mouse: Shared<ControlResponseJs> = event_response.clone();

    let mouse_move_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::MouseEvent| {
            let mut borrowed = response_clone_mouse.borrow_mut();

            borrowed.movement_x = event.movement_x() as f64;
            borrowed.movement_y = event.movement_y() as f64;
            borrowed.on_left_click = event.which() == 1;
            borrowed.on_right_click = event.which() == 3;

            /*
            borrowed.on_shift = event.get_modifier_state("Shift");
            borrowed.on_w = event.get_modifier_state("w");
            borrowed.on_a = event.get_modifier_state("a");
            borrowed.on_s = event.get_modifier_state("s");
            borrowed.on_d = event.get_modifier_state("d");
            */
        }) as Box<dyn FnMut(_)>);

    let response_clone_wheel: Shared<ControlResponseJs> = event_response.clone();

    let mouse_wheel_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::WheelEvent| {
            let mut borrowed = response_clone_wheel.borrow_mut();

            borrowed.on_wheel = true;
            borrowed.wheel_delta_y = event.delta_y();
        }) as Box<dyn FnMut(_)>);

    let response_clone_key_down: Shared<ControlResponseJs> = event_response.clone();

    let key_down_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::KeyboardEvent| {
            let mut borrowed = response_clone_key_down.borrow_mut();

            if event.shift_key() {
                borrowed.on_shift = true;
            }
            if event.key() == "w" || event.key() == "W" {
                borrowed.on_w = true;
            }
            if event.key() == "a" || event.key() == "A" {
                borrowed.on_a = true;
            }
            if event.key() == "s" || event.key() == "S" {
                borrowed.on_s = true;
            }
            if event.key() == "d" || event.key() == "D" {
                borrowed.on_d = true;
            }
        }) as Box<dyn FnMut(_)>);

    let response_clone_key_up: Shared<ControlResponseJs> = event_response.clone();

    let key_up_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::KeyboardEvent| {
            let mut borrowed = response_clone_key_up.borrow_mut();

            if event.key() == "shift" {
                borrowed.on_shift = false;
            }
            if event.key() == "w" || event.key() == "W" {
                borrowed.on_w = false;
            }
            if event.key() == "a" || event.key() == "A" {
                borrowed.on_a = false;
            }
            if event.key() == "s" || event.key() == "S" {
                borrowed.on_s = false;
            }
            if event.key() == "d" || event.key() == "D" {
                borrowed.on_d = false;
            }
        }) as Box<dyn FnMut(_)>);

    let response_clone_blur: Shared<ControlResponseJs> = event_response.clone();

    let blur_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |_event: web_sys::UiEvent| {
            let mut borrowed = response_clone_blur.borrow_mut();
            borrowed.on_a = false;
            borrowed.on_d = false;
            borrowed.on_s = false;
            borrowed.on_w = false;
            borrowed.on_shift = false;
        }) as Box<dyn FnMut(_)>);

    let response_clone_context_menu: Shared<ControlResponseJs> = event_response.clone();

    let context_menu_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |_event: web_sys::MouseEvent| {
            let mut borrowed = response_clone_context_menu.borrow_mut();
            borrowed.on_a = false;
            borrowed.on_d = false;
            borrowed.on_s = false;
            borrowed.on_w = false;
            borrowed.on_shift = false;
        }) as Box<dyn FnMut(_)>);

    let response_clone_touch: Shared<ControlResponseJs> = event_response.clone();

    let touch_closure: wasm_bindgen::prelude::Closure<dyn FnMut(_)> =
        wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::TouchEvent| {
            let mut borrowed = response_clone_touch.borrow_mut();
            let touches = event.touches();
            let touch_count = touches.length();
            let event_type = event.type_();

            if event_type == "touchend" || event_type == "touchcancel" {
                borrowed.on_left_click = false;
                borrowed.movement_x = 0.0;
                borrowed.movement_y = 0.0;
                borrowed.pinch_distance = 0.0;
                if let Some((x, y)) = touch_point(&touches, 0) {
                    borrowed.touch_x = x;
                    borrowed.touch_y = y;
                }
                return;
            }

            event.prevent_default();

            if touch_count == 1 {
                if let Some((x, y)) = touch_point(&touches, 0) {
                    if event_type == "touchstart" {
                        borrowed.movement_x = 0.0;
                        borrowed.movement_y = 0.0;
                    } else {
                        let delta_x = (x - borrowed.touch_x) as f64;
                        let delta_y = (y - borrowed.touch_y) as f64;
                        borrowed.movement_x = delta_x * TOUCH_DRAG_SENSITIVITY;
                        borrowed.movement_y = delta_y * TOUCH_DRAG_SENSITIVITY;
                    }
                    borrowed.touch_x = x;
                    borrowed.touch_y = y;
                    borrowed.on_left_click = true;
                }
                borrowed.pinch_distance = 0.0;
            } else if touch_count >= 2 {
                let distance = pinch_distance(&touches);
                let previous_distance = borrowed.pinch_distance;
                if event_type == "touchmove" && previous_distance > 0.0 {
                    borrowed.on_wheel = true;
                    borrowed.wheel_delta_y = (previous_distance - distance) * PINCH_ZOOM_FACTOR;
                }
                borrowed.pinch_distance = distance;
                borrowed.on_left_click = false;
                borrowed.movement_x = 0.0;
                borrowed.movement_y = 0.0;
            }
        }) as Box<dyn FnMut(_)>);

    for event_name in ["touchstart", "touchmove", "touchend", "touchcancel"] {
        canvas
            .add_event_listener_with_callback(event_name, touch_closure.as_ref().unchecked_ref())
            .unwrap();
    }
    touch_closure.forget();

    canvas
        .add_event_listener_with_callback("mousemove", mouse_move_closure.as_ref().unchecked_ref())
        .unwrap();
    mouse_move_closure.forget();

    canvas
        .add_event_listener_with_callback("wheel", mouse_wheel_closure.as_ref().unchecked_ref())
        .unwrap();
    mouse_wheel_closure.forget();

    window
        .add_event_listener_with_callback("keydown", key_down_closure.as_ref().unchecked_ref())
        .unwrap();
    key_down_closure.forget();

    window
        .add_event_listener_with_callback("keyup", key_up_closure.as_ref().unchecked_ref())
        .unwrap();
    key_up_closure.forget();

    window
        .add_event_listener_with_callback("blur", blur_closure.as_ref().unchecked_ref())
        .unwrap();
    blur_closure.forget();

    window
        .add_event_listener_with_callback(
            "contextmenu",
            context_menu_closure.as_ref().unchecked_ref(),
        )
        .unwrap();
    context_menu_closure.forget();
}
