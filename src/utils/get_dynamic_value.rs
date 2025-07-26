use std::any::Any;

pub fn get_dynamic_value<A: Clone + 'static>(any_value: &Box<dyn Any>) -> A {
    any_value
        .downcast_ref::<A>()
        .expect("Expected value of requested type")
        .clone()
}
