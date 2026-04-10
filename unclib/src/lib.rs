pub use unclib_core::init;
use unclib_core::{UNC_NUMBER, UNC_NUMBER_CTOR};
use wrapped_mono::{Domain, Method, Object};

/// # Example:
/// ```
/// use unclib::UncNumber;
/// unclib::init();
/// let val = UncNumber::new(42.0);
/// ```
pub struct UncNumber {
    inner: Object,
}

impl UncNumber {
    pub fn new(v: f64) -> Self {
        let obj = Object::new(
            &Domain::get_current().expect("unclib is not initialized"),
            &*UNC_NUMBER,
        );
        UNC_NUMBER_CTOR.with(|ctor| ctor.invoke(Some(obj.clone()), (v,))).unwrap();

        Self { inner: obj }
    }
}

// pub struct UFloat {
//     inner: UncNumber,
// }
