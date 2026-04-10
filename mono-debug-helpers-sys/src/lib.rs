#![allow(non_camel_case_types)]
#![allow(non_upper_case_globals)]

#![allow(unused_imports)]
use wrapped_mono::binds::*;

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
