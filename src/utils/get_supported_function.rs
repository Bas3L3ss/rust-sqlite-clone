const SUPPORTED_FUNCS: &[&str] = &["sum", "count", "avg"];

pub fn get_supported_func(name: &str) -> bool {
    SUPPORTED_FUNCS.contains(&name)
}
