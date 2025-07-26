use std::any::Any;

pub trait CloneAny {
    fn clone_any(&self) -> Box<dyn Any>;
}

impl<T: Any + Clone> CloneAny for T {
    fn clone_any(&self) -> Box<dyn Any> {
        Box::new(self.clone())
    }
}

/// Helper function to clone a Box<dyn Any>
pub fn clone_box_any(b: &Box<dyn Any>) -> Box<dyn Any> {
    // Try to downcast to known types and clone
    if let Some(v) = b.downcast_ref::<String>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<u64>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<i64>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<i32>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<u32>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<f64>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<f32>() {
        Box::new(v.clone())
    } else if let Some(v) = b.downcast_ref::<Vec<u8>>() {
        Box::new(v.clone())
    } else {
        panic!("Attempted to clone unsupported Box<dyn Any> type");
    }
}
