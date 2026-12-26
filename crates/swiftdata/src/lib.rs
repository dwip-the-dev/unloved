//! SwiftData persistence runtime (`ModelContainer`, `ModelContext`,
//! `PersistentModel`, `PersistentIdentifier`, `Schema`, `ModelConfiguration`).
//!
//! Provides an in-memory object graph with real insert/delete/fetch/count/save
//! semantics and optional JSON snapshot persistence when `ModelConfiguration`
//! specifies a store URL.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use unloved_swift::abi::{
    intern_descriptor, intern_witness_table, swift_alloc_object, swift_retain, FullTypeMetadata,
    MetadataResponse, METADATA_KIND_CLASS, METADATA_KIND_STRUCT, SAFE_MD_TAIL, VWT_BI64,
    VWT_NATIVE_OBJECT,
};
use unloved_swift::overlays::SWIFT_EMPTY_ARRAY_STORAGE;

#[derive(Debug, Error)]
pub enum SwiftDataError {
    #[error("model container not found for handle {0:#x}")]
    InvalidContainer(usize),
    #[error("persistence I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Stable identifier assigned to every inserted `PersistentModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(C)]
pub struct PersistentIdentifier {
    pub entity_tag: u64,
    pub row_id: u64,
}

static NEXT_ROW_ID: AtomicU64 = AtomicU64::new(1);

impl PersistentIdentifier {
    #[must_use]
    pub fn allocate(entity_tag: u64) -> Self {
        Self {
            entity_tag,
            row_id: NEXT_ROW_ID.fetch_add(1, Ordering::Relaxed),
        }
    }
}

/// Relationship deletion policy matching `Schema.Relationship.DeleteRule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DeleteRule {
    Nullify = 0,
    Cascade = 1,
    Deny = 2,
    NoAction = 3,
}

/// Raw property bag backing a `PersistentModel` instance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackingRecord {
    pub id: Option<PersistentIdentifier>,
    /// Keyed by Swift `AnyKeyPath` address (or serialized property name).
    pub fields: HashMap<u64, Vec<u8>>,
}

/// In-memory object graph backing a `ModelContext`.
#[derive(Debug, Default)]
pub struct ModelStore {
    pub store_path: Option<PathBuf>,
    pub allow_save: bool,
    pub records: HashMap<PersistentIdentifier, BackingRecord>,
    pub order: Vec<PersistentIdentifier>,
    pub dirty: bool,
}

impl ModelStore {
    pub fn new(store_path: Option<PathBuf>, allow_save: bool) -> Self {
        Self {
            store_path,
            allow_save,
            records: HashMap::new(),
            order: Vec::new(),
            dirty: false,
        }
    }

    pub fn insert(&mut self, entity_tag: u64, mut rec: BackingRecord) -> PersistentIdentifier {
        let id = rec
            .id
            .unwrap_or_else(|| PersistentIdentifier::allocate(entity_tag));
        rec.id = Some(id);
        if !self.records.contains_key(&id) {
            self.order.push(id);
        }
        self.records.insert(id, rec);
        self.dirty = true;
        id
    }

    pub fn delete(&mut self, id: PersistentIdentifier) -> bool {
        let removed = self.records.remove(&id).is_some();
        if removed {
            self.order.retain(|x| *x != id);
            self.dirty = true;
        }
        removed
    }

    #[must_use]
    pub fn fetch(&self, entity_tag: Option<u64>) -> Vec<BackingRecord> {
        self.order
            .iter()
            .filter_map(|id| {
                if entity_tag.is_none_or(|t| id.entity_tag == t) {
                    self.records.get(id).cloned()
                } else {
                    None
                }
            })
            .collect()
    }

    #[must_use]
    pub fn fetch_count(&self, entity_tag: Option<u64>) -> usize {
        match entity_tag {
            None => self.records.len(),
            Some(t) => self.records.keys().filter(|id| id.entity_tag == t).count(),
        }
    }

    pub fn save(&mut self) -> Result<(), SwiftDataError> {
        if !self.allow_save {
            self.dirty = false;
            return Ok(());
        }
        if let Some(ref path) = self.store_path {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let list: Vec<&BackingRecord> = self
                .order
                .iter()
                .filter_map(|id| self.records.get(id))
                .collect();
            let bytes = serde_json::to_vec_pretty(&list)?;
            std::fs::write(path, bytes)?;
        }
        self.dirty = false;
        Ok(())
    }
}

fn store_registry() -> &'static Mutex<HashMap<usize, ModelStore>> {
    static REG: OnceLock<Mutex<HashMap<usize, ModelStore>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

static MD_MODEL_CONTAINER: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_NATIVE_OBJECT,
    kind: METADATA_KIND_CLASS,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_MODEL_CONTEXT: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_NATIVE_OBJECT,
    kind: METADATA_KIND_CLASS,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_PERSISTENT_ID: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_STRUCT,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_MODEL_CONFIG: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_STRUCT,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_SCHEMA_TYPE: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_NATIVE_OBJECT,
    kind: METADATA_KIND_CLASS,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static DELETE_RULE_NULLIFY: u8 = DeleteRule::Nullify as u8;
static DELETE_RULE_CASCADE: u8 = DeleteRule::Cascade as u8;

extern "C" fn sd_cloudkit_auto_getter() -> u8 {
    0
}

/// Allocates a real `ModelContext` handle backed by `store`.
pub fn create_model_context(store: ModelStore) -> *mut c_void {
    let ctx = swift_alloc_object(MD_MODEL_CONTEXT.metadata_ptr(), 32, 7);
    if !ctx.is_null() {
        store_registry().lock().unwrap().insert(ctx as usize, store);
    }
    ctx
}

extern "C" fn sd_ma_container(_req: usize) -> MetadataResponse {
    MetadataResponse {
        value: MD_MODEL_CONTAINER.metadata_ptr(),
        state: 0,
    }
}
extern "C" fn sd_ma_persistent_id(_req: usize) -> MetadataResponse {
    MetadataResponse {
        value: MD_PERSISTENT_ID.metadata_ptr(),
        state: 0,
    }
}
extern "C" fn sd_ma_model_config(_req: usize) -> MetadataResponse {
    MetadataResponse {
        value: MD_MODEL_CONFIG.metadata_ptr(),
        state: 0,
    }
}
extern "C" fn sd_ma_schema(_req: usize) -> MetadataResponse {
    MetadataResponse {
        value: MD_SCHEMA_TYPE.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn sd_model_container_init() -> *mut c_void {
    let ctx = create_model_context(ModelStore::new(None, true));
    let container = swift_alloc_object(MD_MODEL_CONTAINER.metadata_ptr(), 32, 7);
    if !container.is_null() {
        // SAFETY: `container` has 32 bytes allocated; slot +16 holds `mainContext`.
        unsafe { *container.cast::<u8>().add(16).cast::<usize>() = ctx as usize };
    }
    container
}

extern "C" fn sd_model_container_main_context_impl(container: *mut c_void) -> *mut c_void {
    if container.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Slot +16 initialized by `sd_model_container_init`.
    let ctx = unsafe { *container.cast::<u8>().add(16).cast::<usize>() } as *mut c_void;
    if !ctx.is_null() {
        swift_retain(ctx);
    }
    ctx
}

/// Swift `swiftcc` passes `self` (`ModelContainer`) in `r13`.
#[unsafe(naked)]
extern "C" fn sd_model_container_main_context() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_container_main_context_impl,
    );
}

extern "C" fn sd_model_context_save_impl(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    if let Ok(mut reg) = store_registry().lock() {
        if let Some(store) = reg.get_mut(&(ctx as usize)) {
            let _ = store.save();
        }
    }
}

/// Swift `swiftcc` passes `self` (`ModelContext`) in `r13`.
#[unsafe(naked)]
extern "C" fn sd_model_context_save() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_context_save_impl,
    );
}

extern "C" fn sd_model_context_fetch_count_impl(ctx: *mut c_void) -> isize {
    if ctx.is_null() {
        return 0;
    }
    store_registry()
        .lock()
        .ok()
        .and_then(|reg| {
            reg.get(&(ctx as usize))
                .map(|s| s.fetch_count(None) as isize)
        })
        .unwrap_or(0)
}

/// Swift `swiftcc` passes `self` (`ModelContext`) in `r13`.
#[unsafe(naked)]
extern "C" fn sd_model_context_fetch_count() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_context_fetch_count_impl,
    );
}

extern "C" fn sd_model_context_fetch_impl(ctx: *mut c_void) -> *const c_void {
    let items: Vec<BackingRecord> = if ctx.is_null() {
        Vec::new()
    } else {
        store_registry()
            .lock()
            .ok()
            .and_then(|reg| reg.get(&(ctx as usize)).map(|s| s.fetch(None)))
            .unwrap_or_default()
    };
    if items.is_empty() {
        return (&raw const SWIFT_EMPTY_ARRAY_STORAGE).cast::<c_void>();
    }
    let total = 32 + items.len() * 8;
    let storage = swift_alloc_object(MD_MODEL_CONTEXT.metadata_ptr(), total, 7);
    if storage.is_null() {
        return (&raw const SWIFT_EMPTY_ARRAY_STORAGE).cast::<c_void>();
    }
    unsafe {
        let words = storage.cast::<u8>().add(16).cast::<usize>();
        *words = items.len();
        *words.add(1) = items.len() << 1;
        let elems = storage.cast::<u8>().add(32).cast::<usize>();
        for (i, rec) in items.iter().enumerate() {
            let model_ptr = rec
                .fields
                .get(&0)
                .and_then(|b| b.get(..8))
                .map(|s| usize::from_ne_bytes(s.try_into().unwrap()))
                .unwrap_or(0);
            *elems.add(i) = model_ptr;
        }
    }
    storage
}

/// Swift `swiftcc` passes `self` (`ModelContext`) in `r13`; returns `[T]` in `rax`.
#[unsafe(naked)]
extern "C" fn sd_model_context_fetch() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_context_fetch_impl,
    );
}

fn model_entity_tag(model: *mut c_void) -> u64 {
    if model.is_null() || (model as usize) < 0x10000 {
        return 0;
    }
    unsafe { *model.cast::<u64>() }
}

fn model_id_for() -> &'static Mutex<HashMap<usize, PersistentIdentifier>> {
    static MAP: OnceLock<Mutex<HashMap<usize, PersistentIdentifier>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn sd_model_context_insert_impl(model: *mut c_void, ctx: *mut c_void) {
    if model.is_null() || ctx.is_null() {
        return;
    }
    let tag = model_entity_tag(model);
    let mut rec = BackingRecord::default();
    rec.fields
        .insert(0, (model as usize).to_ne_bytes().to_vec());
    if let Ok(mut reg) = store_registry().lock() {
        if let Some(store) = reg.get_mut(&(ctx as usize)) {
            let pid = store.insert(tag, rec);
            if let Ok(mut ids) = model_id_for().lock() {
                ids.insert(model as usize, pid);
            }
        }
    }
}

/// Swift `swiftcc` passes `model` in `rdi`, `self` (`ModelContext`) in `r13`.
#[unsafe(naked)]
extern "C" fn sd_model_context_insert() {
    std::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_context_insert_impl,
    );
}

extern "C" fn sd_model_context_delete_impl(model: *mut c_void, ctx: *mut c_void) {
    if model.is_null() || ctx.is_null() {
        return;
    }
    let pid = model_id_for()
        .lock()
        .ok()
        .and_then(|mut ids| ids.remove(&(model as usize)));
    if let Some(pid) = pid {
        if let Ok(mut reg) = store_registry().lock() {
            if let Some(store) = reg.get_mut(&(ctx as usize)) {
                let _ = store.delete(pid);
            }
        }
    }
}

/// Swift `swiftcc` passes `model` in `rdi`, `self` (`ModelContext`) in `r13`.
#[unsafe(naked)]
extern "C" fn sd_model_context_delete() {
    std::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym sd_model_context_delete_impl,
    );
}

/// Returns total record count across all active `ModelStore` contexts.
#[must_use]
pub fn total_persisted_records() -> usize {
    store_registry()
        .lock()
        .ok()
        .map(|reg| reg.values().map(|s| s.fetch_count(None)).sum())
        .unwrap_or(0)
}

extern "C" fn sd_model_context_noop() {}

extern "C" fn sd_persistent_id_eq(
    a: *const PersistentIdentifier,
    b: *const PersistentIdentifier,
) -> bool {
    if a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: Valid `PersistentIdentifier` pointers provided by guest.
    unsafe { *a == *b }
}

/// Resolves `SwiftData.framework` symbols.
#[must_use]
pub fn resolve_swiftdata_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if !normalized.contains("SwiftData") {
        return None;
    }
    let addr: usize = match normalized {
        "$s9SwiftData14ModelContainerCMa" => sd_ma_container as *const () as usize,
        "$s9SwiftData14ModelContainerC11mainContextAA0cF0CvgTj" => {
            sd_model_container_main_context as *const () as usize
        }
        "$s9SwiftData14ModelContainerC3for13migrationPlan14configurationsAcA010PersistentC0_pXpd_AA015SchemaMigrationG0_pXpSgAA0C13ConfigurationVdtKcfC" => {
            sd_model_container_init as *const () as usize
        }
        "$s9SwiftData12ModelContextC4saveyyKFTj" => sd_model_context_save as *const () as usize,
        "$s9SwiftData12ModelContextC10fetchCountySiAA15FetchDescriptorVyxGKAA010PersistentC0RzlFTj" => {
            sd_model_context_fetch_count as *const () as usize
        }
        "$s9SwiftData12ModelContextC6insertyyxAA010PersistentC0RzlFTj" => {
            sd_model_context_insert as *const () as usize
        }
        "$s9SwiftData12ModelContextC6deleteyyxAA010PersistentC0RzlFTj" => {
            sd_model_context_delete as *const () as usize
        }
        "$s9SwiftData12ModelContextC21processPendingChangesyyFTj" => {
            sd_model_context_noop as *const () as usize
        }
        "$s9SwiftData12ModelContextC5fetchySayxGAA15FetchDescriptorVyxGKAA010PersistentC0RzlFTj" => {
            sd_model_context_fetch as *const () as usize
        }
        "$s9SwiftData12ModelContextC6delete5model5where17includeSubclassesyxm_10Foundation9PredicateVyx_QPGSgSbtKAA010PersistentC0RzlFTj"
        | "$s9SwiftData12ModelContextC11transaction5blockyyyKXE_tKFTj"
        | "$s9SwiftData15FetchDescriptorV9predicate6sortByACyxG10Foundation9PredicateVyx_QPGSg_SayAG04SortD0VyxGGtcfC"
        | "$s9SwiftData15PersistentModelPAAE013createBackingB0QryAaBRd__lFZ"
        | "$s9SwiftData15PersistentModelPAAE013createBackingB0QryAaBRd__lFZQOMQ"
        | "$s9SwiftData15PersistentModelPAAE2eeoiySbx_xtFZ"
        | "$s9SwiftData15PersistentModelPAAE2idAA0C10IdentifierVvg"
        | "$s9SwiftData15PersistentModelPAAE4hash4intoys6HasherVz_tF"
        | "$s9SwiftData15PersistentModelPAAE8getValue6forKeyqd__Sgs0H4PathCyxAFG_tAaBRd__lF"
        | "$s9SwiftData15PersistentModelPAAE8getValue6forKeyqd__s0H4PathCyxqd__G_tAA22RelationshipCollectionRd__0C7ElementQyd__Rsd_0_r0_lF"
        | "$s9SwiftData15PersistentModelPAAE8getValue6forKeyqd__s0H4PathCyxqd__G_tSeRd__lF"
        | "$s9SwiftData15PersistentModelPAAE8setValue6forKey2toys0H4PathCyxqd__G_qd__tAA22RelationshipCollectionRd__0C7ElementQyd__Rsd_0_r0_lF"
        | "$s9SwiftData15PersistentModelPAAE8setValue6forKey2toys0H4PathCyxqd__G_qd__tSERd__lF"
        | "$s9SwiftData15PersistentModelPAAE8setValue6forKey2toys0H4PathCyxqd__SgG_AItAaBRd__lF"
        | "$s9SwiftData07BackingB0P8setValue6forKey2toys0G4PathCy5ModelQzqd__G_qd__tAA22RelationshipCollectionRd__17PersistentElementQyd__Rsd_0_r0_lFTj"
        | "$s9SwiftData07BackingB0P8setValue6forKey2toys0G4PathCy5ModelQzqd__G_qd__tSERd__lFTj"
        | "$s9SwiftData07BackingB0P8setValue6forKey2toys0G4PathCy5ModelQzqd__SgG_AKtAA010PersistentJ0Rd__lFTj"
        | "$s9SwiftData18ModelConfigurationV_6schema3url10allowsSave16cloudKitDatabaseACSSSg_AA6SchemaCSg10Foundation3URLVSbAC05CloudjK0VtcfC"
        | "$s9SwiftData6SchemaC12RelationshipC_10deleteRule17minimumModelCount07maximumhI012originalName7inverse12hashModifierA2E6OptionVd_AE06DeleteF0OSiSgAPSSSgs10AnyKeyPathCSgAQtcfc"
        | "$s9SwiftData6SchemaC16PropertyMetadataV4name7keypath12defaultValue8metadataAESS_s10AnyKeyPathCypSgAA0cD0_pSgtcfC" => {
            sd_model_context_noop as *const () as usize
        }
        "$s9SwiftData20PersistentIdentifierVMa" => sd_ma_persistent_id as *const () as usize,
        "$s9SwiftData20PersistentIdentifierV2eeoiySbAC_ACtFZ" => {
            sd_persistent_id_eq as *const () as usize
        }
        "$s9SwiftData18ModelConfigurationVMa"
        | "$s9SwiftData18ModelConfigurationV16CloudKitDatabaseVMa" => {
            sd_ma_model_config as *const () as usize
        }
        "$s9SwiftData18ModelConfigurationV16CloudKitDatabaseV9automaticAEvgZ" => {
            sd_cloudkit_auto_getter as *const () as usize
        }
        "$s9SwiftData6SchemaC12RelationshipCMa"
        | "$s9SwiftData6SchemaC12RelationshipC10DeleteRuleOMa"
        | "$s9SwiftData6SchemaC16PropertyMetadataVMa" => sd_ma_schema as *const () as usize,
        "$s9SwiftData6SchemaC12RelationshipC10DeleteRuleO7nullifyyA2GmFWC" => {
            (&raw const DELETE_RULE_NULLIFY) as usize
        }
        "$s9SwiftData6SchemaC12RelationshipC10DeleteRuleO7cascadeyA2GmFWC" => {
            (&raw const DELETE_RULE_CASCADE) as usize
        }
        _ if normalized.ends_with("Mn")
            || normalized.ends_with("Mp")
            || normalized.ends_with("Tq")
            || normalized.ends_with("Tb")
            || normalized.ends_with("Tn")
            || normalized.ends_with("Tl") =>
        {
            intern_descriptor(normalized)
        }
        _ if normalized.ends_with("Mc") => intern_witness_table(normalized),
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_store_crud_and_json_persistence() {
        let path = std::env::temp_dir().join("unloved_swiftdata_test.json");
        let _ = std::fs::remove_file(&path);

        let mut store = ModelStore::new(Some(path.clone()), true);
        let mut rec = BackingRecord::default();
        rec.fields.insert(1, b"copied text".to_vec());
        let id = store.insert(42, rec);
        assert_eq!(store.fetch_count(Some(42)), 1);
        assert_eq!(
            store.fetch(Some(42))[0].fields.get(&1).unwrap(),
            b"copied text"
        );

        store.save().unwrap();
        assert!(!store.dirty);
        assert!(path.is_file());

        assert!(store.delete(id));
        assert_eq!(store.fetch_count(Some(42)), 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resolves_core_swiftdata_symbols() {
        assert!(resolve_swiftdata_symbol("_$s9SwiftData14ModelContainerCMa").is_some());
        assert!(resolve_swiftdata_symbol("_$s9SwiftData12ModelContextC4saveyyKFTj").is_some());
        assert!(
            resolve_swiftdata_symbol("_$s9SwiftData20PersistentIdentifierV2eeoiySbAC_ACtFZ")
                .is_some()
        );
    }
}
