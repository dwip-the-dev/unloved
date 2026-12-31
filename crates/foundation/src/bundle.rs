use super::*;
use crate::url::*;

pub fn lookup_localized_string(
    bundle: unloved_corefoundation::CFTypeRef,
    key: &str,
    table: Option<&str>,
) -> Option<String> {
    type StringsCache = HashMap<(std::path::PathBuf, String), HashMap<String, String>>;
    static CACHE: OnceLock<Mutex<StringsCache>> = OnceLock::new();
    let table_name = table.filter(|t| !t.is_empty()).unwrap_or("Localizable");
    let bundle_ref = if !bundle.is_null() {
        bundle
    } else {
        cf_bundle_get_main_bundle()
    };
    let bundle_path = match unsafe { cf_payload_ref(bundle_ref) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cache_key = (bundle_path.clone(), table_name.to_string());
    if let Ok(guard) = cache.lock() {
        if let Some(table_map) = guard.get(&cache_key) {
            return table_map.get(key).cloned();
        }
    }
    let filename = format!("{table_name}.strings");
    let candidates = [
        bundle_path
            .join("Contents/Resources/en.lproj")
            .join(&filename),
        bundle_path
            .join("Contents/Resources/Base.lproj")
            .join(&filename),
        bundle_path.join("Resources/en.lproj").join(&filename),
        bundle_path
            .join("Versions/A/Resources/en.lproj")
            .join(&filename),
        bundle_path.join("en.lproj").join(&filename),
    ];
    let mut parsed = HashMap::new();
    for c in candidates {
        if let Ok(bytes) = std::fs::read(&c) {
            let text = url::decode_strings_file(&bytes);
            parsed = url::parse_dot_strings(&text);
            break;
        }
    }
    let result = parsed.get(key).cloned();
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, parsed);
    }
    result
}

pub(crate) extern "C" fn nsbundle_localized_string(
    this: Id,
    _cmd: Sel,
    key: Id,
    value: Id,
    table: Id,
) -> Id {
    let Some(k) = cfstring_to_rust(key.cast()) else {
        return value;
    };
    let tbl = cfstring_to_rust(table.cast());
    if let Some(found) = lookup_localized_string(this.cast(), &k, tbl.as_deref()) {
        return cfstring_from_str(&found).cast_mut().cast();
    }
    if let Some(v) = cfstring_to_rust(value.cast()) {
        if !v.is_empty() {
            return value;
        }
    }
    key
}

pub(crate) fn register_nsbundle() {
    register_native_class(
        "NSBundle",
        Some("NSObject"),
        64,
        &[
            (
                "bundlePath",
                crate::url::nsbundle_bundle_path as *const () as usize,
            ),
            (
                "bundleIdentifier",
                crate::url::nsbundle_bundle_identifier as *const () as usize,
            ),
            (
                "pathForResource:ofType:",
                crate::url::nsbundle_path_for_resource_of_type as *const () as usize,
            ),
            (
                "URLForResource:withExtension:",
                crate::url::nsbundle_url_for_resource_of_type as *const () as usize,
            ),
            (
                "URLForResource:withExtension:subdirectory:",
                crate::url::nsbundle_url_for_resource_subpath as *const () as usize,
            ),
            (
                "URLsForResourcesWithExtension:subdirectory:",
                crate::url::nsbundle_urls_for_resources_with_extension_subdirectory as *const ()
                    as usize,
            ),
            (
                "imageForResource:",
                crate::url::nsbundle_image_for_resource as *const () as usize,
            ),
            (
                "localizedStringForKey:value:table:",
                nsbundle_localized_string as *const () as usize,
            ),
            (
                "bundleURL",
                crate::url::nsbundle_bundle_url as *const () as usize,
            ),
            (
                "resourceURL",
                crate::url::nsbundle_resource_url as *const () as usize,
            ),
            (
                "resourcePath",
                crate::url::nsbundle_resource_path as *const () as usize,
            ),
            (
                "initWithURL:",
                crate::url::nsbundle_with_url as *const () as usize,
            ),
            (
                "initWithPath:",
                crate::url::nsbundle_with_path as *const () as usize,
            ),
            (
                "privateFrameworksURL",
                crate::url::nsbundle_private_frameworks_url as *const () as usize,
            ),
            ("load", crate::url::nsbundle_load as *const () as usize),
            (
                "isLoaded",
                crate::url::nsbundle_is_loaded as *const () as usize,
            ),
            (
                "infoDictionary",
                crate::url::nsbundle_info_dictionary as *const () as usize,
            ),
            (
                "objectForInfoDictionaryKey:",
                crate::url::nsbundle_object_for_info_key as *const () as usize,
            ),
        ],
        &[
            (
                "mainBundle",
                crate::url::nsbundle_main as *const () as usize,
            ),
            (
                "bundleWithIdentifier:",
                crate::url::nsbundle_with_identifier as *const () as usize,
            ),
            (
                "bundleWithURL:",
                crate::url::nsbundle_with_url as *const () as usize,
            ),
            (
                "bundleWithPath:",
                crate::url::nsbundle_with_path as *const () as usize,
            ),
            (
                "bundleForClass:",
                crate::url::nsbundle_for_class as *const () as usize,
            ),
        ],
    );
}
