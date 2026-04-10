use cab::Cabinet;
use mono_debug_helpers_sys::{mono_method_desc_new, mono_method_desc_search_in_class};
use msi::{Package, Select};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::{c_void, CStr};
use std::fmt::Debug;
use std::fs::{create_dir_all, File};
use std::io::{ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{env, ptr};
use wrapped_mono::binds::{
    mono_class_get_methods, mono_method_get_name, mono_method_signature,
    mono_signature_get_params, mono_type_get_name_full, MonoMethod,
    MonoTypeNameFormat_MONO_TYPE_NAME_FORMAT_FULL_NAME,
};
use wrapped_mono::Assembly;
use wrapped_mono::{jit, Class, Method};

pub fn init() -> Result<(), Box<dyn Error>> {
    let dlldir = extract_msi()?;

    let domain = jit::init("unclib", None);
    let mut assemblies = vec![];
    for dll in dlldir.read_dir()? {
        let dll = dll?;
        let Some(ass) = domain.assembly_open(dll.path().to_str().ok_or("dll path not utf8")?)
        else {
            println!("could not load {}", dll.path().display());
            continue;
        };
        assemblies.push(ass);
    }

    Ok(())
}

#[test]
fn test_init() -> Result<(), Box<dyn Error>> {
    init()
}

pub fn method_from_desc_in_class(desc: &CStr, class: &Class) -> Option<*mut MonoMethod> {
    let desc = desc.as_ptr();
    unsafe {
        let desc = mono_method_desc_new(desc, 0);
        if desc.is_null() {
            return None;
        }
        Some(mono_method_desc_search_in_class(desc, class.get_ptr()))
    }
}

pub static UNC_NUMBER: LazyLock<Class> = LazyLock::new(|| {
    let img = Assembly::assembly_loaded("Metas.UncLib.LinProp")
        .expect("Assembly not found")
        .get_image();
    Class::from_name(&img, "Metas.UncLib.LinProp", "UncNumber").expect("Class not found")
});

thread_local! {
    pub static UNC_NUMBER_CTOR: Method<(f64,)> = unsafe {
        Method::from_ptr_checked(method_from_desc_in_class(c":.ctor(double)", &*UNC_NUMBER).unwrap()).unwrap()
    }
}

unsafe fn print_sig(method: *mut MonoMethod, name: impl Debug) {
    unsafe {
        let signature = mono_method_signature(method);
        eprint!("{:?}(", name);
        let mut param_iter: *mut c_void = ptr::null_mut();
        loop {
            let param = mono_signature_get_params(signature, &mut param_iter);
            if param.is_null() {
                break;
            }
            let name = CStr::from_ptr(mono_type_get_name_full(
                param,
                MonoTypeNameFormat_MONO_TYPE_NAME_FORMAT_FULL_NAME,
            ));
            eprint!("{:p} {:?}, ", param, name);
        }
        eprintln!(")");
    }
}

unsafe fn print_methods() {
    unsafe {
        let mut method_iter: *mut c_void = ptr::null_mut();
        loop {
            let method = mono_class_get_methods(UNC_NUMBER.get_ptr(), &mut method_iter);
            if method.is_null() {
                break;
            }
            let name = CStr::from_ptr(mono_method_get_name(method));
            if name.to_bytes() != b".ctor" {
                continue;
            }
            print_sig(method, name);
        }
    }
}

fn extract_msi() -> Result<PathBuf, Box<dyn Error>> {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR")?;
    let target = Path::new(&manifest_dir).join("lib");
    create_dir_all(&target)?;
    let path = format!("{}/../metas_unclib_setup_v2.9.4-e.msi", manifest_dir);
    if !Path::new(&path).try_exists()? {
        panic!("{} not found", path);
    }

    let mut package = msi::open(path)?;
    let medias: HashSet<String> = package
        .select_rows(Select::table("Media"))?
        .map(|r| {
            r["Cabinet"]
                .as_str()
                .unwrap()
                .trim_start_matches('#')
                .to_owned()
        })
        .collect();

    let meta = MetaData::from_msi(&mut package)?;

    for stream_id in package.streams().collect::<Vec<_>>() {
        if !medias.contains(&stream_id) {
            continue;
        }
        let stream = package.read_stream(&stream_id)?;
        let mut cab = match Cabinet::new(stream) {
            Ok(cab) => cab,
            Err(e) if e.kind() == ErrorKind::InvalidData => continue,
            Err(e) => Err(e)?,
        };
        let entries = cab
            .folder_entries()
            .flat_map(|fe| fe.file_entries())
            .cloned()
            .collect::<Vec<_>>();
        for file in entries {
            let filename = meta
                .file2filename
                .get(file.name())
                .ok_or("no filename found")?;
            let filename = filename
                .split_once('|')
                .map(|(_abbrev, full)| full)
                .unwrap_or(filename);
            if !filename.ends_with(".dll") {
                continue;
            }
            let target_path = target.join(filename);
            if target_path.try_exists()? {
                continue;
            }
            let mut reader = cab.read_file(file.name())?;
            let mut writer = File::create(&target_path)?;
            println!("extracting {} to {}", file.name(), target_path.display());
            std::io::copy(&mut reader, &mut writer)?;
        }
    }

    Ok(target)
}

#[derive(Debug, Default)]
struct MetaData {
    dir2parentdir: HashMap<String, String>,
    dir2name: HashMap<String, String>,
    component2dir: HashMap<String, String>,
    file2filename: HashMap<String, String>,
    file2component: HashMap<String, String>,
}

impl MetaData {
    fn from_msi<F: Read + Seek>(package: &mut Package<F>) -> Result<Self, Box<dyn Error>> {
        let mut this = Self::default();
        this.collect_files(package)?;
        this.collect_components(package)?;
        this.collect_directories(package)?;
        Ok(this)
    }

    fn collect_files<F: Read + Seek>(
        &mut self,
        package: &mut Package<F>,
    ) -> Result<(), Box<dyn Error>> {
        for r in package.select_rows(Select::table("File"))? {
            if let Some(file) = r["File"].as_str().map(|x| x.to_owned())
                && let Some(filename) = r["FileName"].as_str().map(|x| x.to_owned())
            {
                self.file2filename.insert(file, filename);
            };
            if let Some(file) = r["File"].as_str().map(|x| x.to_owned())
                && let Some(component) = r["Component_"].as_str().map(|x| x.to_owned())
            {
                self.file2component.insert(file, component);
            };
        }
        Ok(())
    }

    fn collect_components<F: Read + Seek>(
        &mut self,
        package: &mut Package<F>,
    ) -> Result<(), Box<dyn Error>> {
        for r in package.select_rows(Select::table("Component"))? {
            if let Some(comp) = r["Component"].as_str().map(|x| x.to_owned())
                && let Some(dir) = r["Directory_"].as_str().map(|x| x.to_owned())
            {
                self.component2dir.insert(comp, dir);
            };
        }
        Ok(())
    }

    fn collect_directories<F: Read + Seek>(
        &mut self,
        package: &mut Package<F>,
    ) -> Result<(), Box<dyn Error>> {
        for r in package.select_rows(Select::table("Directory"))? {
            if let Some(dir) = r["Directory"].as_str()
                && let Some(dirpar) = r["Directory_Parent"].as_str()
            {
                self.dir2parentdir.insert(dir.to_owned(), dirpar.to_owned());
            };
            if let Some(dir) = r["Directory"].as_str()
                && let Some(default_dir) = r["DefaultDir"].as_str()
            {
                let name = default_dir
                    .split_once('|')
                    .map(|(_, b)| b)
                    .unwrap_or(default_dir)
                    .split_once(':')
                    .map(|(c, _)| c)
                    .unwrap_or_else(|| {
                        default_dir
                            .split_once('|')
                            .map(|(_, b)| b)
                            .unwrap_or(default_dir)
                    });
                self.dir2name.insert(dir.to_owned(), name.to_owned());
            }
        }
        Ok(())
    }
}
