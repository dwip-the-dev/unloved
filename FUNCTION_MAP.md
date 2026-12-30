# Unloved Function Map

Generated from `crates/**/*.rs`.

Scope: every Rust function-like definition found by `fn` declarations.

## `appintents`

### `crates/appintents/src/lib.rs` (8 functions)

- L23: `extern "C" fn ai_false_getter() -> bool {`
- L26: `extern "C" fn ai_auth_policy_getter() -> u8 {`
- L30: `extern "C" fn ai_alloc_box() -> *mut c_void {`
- L35: `extern "C" fn ai_request_confirmation_unsupported() -> usize {`
- L40: `extern "C" fn ai_noop() {}`
- L41: `extern "C" fn ai_zero() -> usize {`
- L47: `pub fn resolve_appintents_symbol(symbol_name: &str) -> Option<usize> {`
- L95: `fn resolves_appintents_symbols() {`

## `appkit`

### `crates/appkit/src/application.rs` (19 functions)

- L5: `pub(crate) extern "C" fn nsapp_shared(cls: Id, _cmd: Sel) -> Id {`
- L15: `pub(crate) extern "C" fn nsapp_set_delegate(_this: Id, _cmd: Sel, delegate: Id) {`
- L21: `pub(crate) extern "C" fn nsapp_delegate(_this: Id, _cmd: Sel) -> Id {`
- L28: `pub(crate) extern "C" fn nsapp_set_activation_policy(_this: Id, _cmd: Sel, _policy: isize) -> bool {`
- L32: `pub(crate) extern "C" fn nsapp_activate(_this: Id, _cmd: Sel, _flag: bool) {}`
- L34: `pub(crate) extern "C" fn nsapp_run(this: Id, _cmd: Sel) {`
- L764: `pub(crate) extern "C" fn nsapp_set_services_provider(_this: Id, _cmd: Sel, _provider: Id) {}`
- L765: `pub(crate) extern "C" fn nsapp_set_application_icon_image(_this: Id, _cmd: Sel, _image: Id) {}`
- L766: `pub(crate) extern "C" fn nsdock_tile_noop(_this: Id, _cmd: Sel, _arg: Id) {}`
- L767: `pub(crate) extern "C" fn nsdock_tile_display(_this: Id, _cmd: Sel) {}`
- L768: `pub(crate) extern "C" fn nsdock_tile_badge_label(_this: Id, _cmd: Sel) -> Id {`
- L771: `pub(crate) extern "C" fn nsapp_dock_tile(_this: Id, _cmd: Sel) -> Id {`
- L779: `pub(crate) extern "C" fn nsapp_main_menu(_this: Id, _cmd: Sel) -> Id {`
- L783: `pub(crate) extern "C" fn nsapp_main_or_key_window(_this: Id, _cmd: Sel) -> Id {`
- L798: `pub(crate) extern "C" fn nsapp_windows(_this: Id, _cmd: Sel) -> Id {`
- L821: `pub(crate) extern "C" fn nsapp_terminate(_this: Id, _cmd: Sel, _sender: Id) {`
- L825: `pub(crate) extern "C" fn nsapp_layout_direction(_this: Id, _cmd: Sel) -> isize {`
- L829: `pub(crate) fn register_nsapplication() {`
- L883: `pub extern "C" fn appkit_nsapplication_main(_argc: c_int, _argv: *const *const c_char) -> c_int {`

### `crates/appkit/src/color.rs` (47 functions)

- L5: `pub(crate) fn make_nscolor(cls: Id, r: f64, g: f64, b: f64, a: f64) -> Id {`
- L14: `pub(crate) extern "C" fn nscolor_rgba(cls: Id, _cmd: Sel, r: f64, g: f64, b: f64, a: f64) -> Id {`
- L17: `pub(crate) extern "C" fn nscolor_red(cls: Id, _cmd: Sel) -> Id {`
- L20: `pub(crate) extern "C" fn nscolor_green(cls: Id, _cmd: Sel) -> Id {`
- L23: `pub(crate) extern "C" fn nscolor_blue(cls: Id, _cmd: Sel) -> Id {`
- L26: `pub(crate) extern "C" fn nscolor_white(cls: Id, _cmd: Sel) -> Id {`
- L29: `pub(crate) extern "C" fn nscolor_black(cls: Id, _cmd: Sel) -> Id {`
- L32: `pub(crate) extern "C" fn nscolor_orange(cls: Id, _cmd: Sel) -> Id {`
- L35: `pub(crate) extern "C" fn nscolor_yellow(cls: Id, _cmd: Sel) -> Id {`
- L38: `pub(crate) extern "C" fn nscolor_pink(cls: Id, _cmd: Sel) -> Id {`
- L41: `pub(crate) extern "C" fn nscolor_purple(cls: Id, _cmd: Sel) -> Id {`
- L44: `pub(crate) extern "C" fn nscolor_teal(cls: Id, _cmd: Sel) -> Id {`
- L47: `pub(crate) extern "C" fn nscolor_indigo(cls: Id, _cmd: Sel) -> Id {`
- L50: `pub(crate) extern "C" fn nscolor_brown(cls: Id, _cmd: Sel) -> Id {`
- L53: `pub(crate) extern "C" fn nscolor_gray(cls: Id, _cmd: Sel) -> Id {`
- L56: `pub(crate) extern "C" fn nscolor_light_gray(cls: Id, _cmd: Sel) -> Id {`
- L59: `pub(crate) extern "C" fn nscolor_dark_gray(cls: Id, _cmd: Sel) -> Id {`
- L62: `pub(crate) extern "C" fn nscolor_cyan(cls: Id, _cmd: Sel) -> Id {`
- L65: `pub(crate) extern "C" fn nscolor_magenta(cls: Id, _cmd: Sel) -> Id {`
- L69: `pub(crate) extern "C" fn nscolor_set_fill(this: Id, _cmd: Sel) {`
- L81: `pub(crate) extern "C" fn nscolor_cgcolor(this: Id, _cmd: Sel) -> *mut std::ffi::c_void {`
- L89: `pub(crate) extern "C" fn nscolor_control_accent(cls: Id, _cmd: Sel) -> Id {`
- L93: `pub(crate) extern "C" fn nscolor_clear(cls: Id, _cmd: Sel) -> Id {`
- L97: `pub(crate) extern "C" fn nscolor_window_bg(cls: Id, _cmd: Sel) -> Id {`
- L101: `pub(crate) extern "C" fn nscolor_using_color_space(this: Id, _cmd: Sel, _space: Id) -> Id {`
- L105: `fn nscolor_components(this: Id) -> (f64, f64, f64, f64) {`
- L117: `pub(crate) extern "C" fn nscolor_red_component(this: Id, _cmd: Sel) -> f64 {`
- L120: `pub(crate) extern "C" fn nscolor_green_component(this: Id, _cmd: Sel) -> f64 {`
- L123: `pub(crate) extern "C" fn nscolor_blue_component(this: Id, _cmd: Sel) -> f64 {`
- L126: `pub(crate) extern "C" fn nscolor_alpha_component(this: Id, _cmd: Sel) -> f64 {`
- L129: `pub(crate) extern "C" fn nscolor_get_rgba(`
- L154: `pub(crate) extern "C" fn nscolor_with_alpha(this: Id, _cmd: Sel, alpha: f64) -> Id {`
- L160: `pub(crate) extern "C" fn nscolorspace_srgb(cls: Id, _cmd: Sel) -> Id {`
- L165: `pub(crate) extern "C" fn nscolor_white_alpha(cls: Id, cmd: Sel, w: f64, a: f64) -> Id {`
- L169: `pub(crate) fn register_nscolor() {`
- L312: `pub(crate) extern "C" fn nsbezier_fill_rect(_cls: Id, _cmd: Sel, rect: CGRect) {`
- L319: `pub(crate) extern "C" fn nsbezier_noop_point(_this: Id, _cmd: Sel, _pt: CGPoint) {}`
- L320: `pub(crate) extern "C" fn nsbezier_noop_f64(_this: Id, _cmd: Sel, _v: f64) {}`
- L321: `pub(crate) extern "C" fn nsbezier_noop(_this: Id, _cmd: Sel) {}`
- L323: `pub(crate) fn register_nsbezierpath() {`
- L346: `pub(crate) extern "C" fn nsscreen_main(cls: Id, _cmd: Sel) -> Id {`
- L351: `pub(crate) extern "C" fn nsscreen_frame(_this: Id, _cmd: Sel) -> CGRect {`
- L361: `pub(crate) extern "C" fn nsscreen_scale(_this: Id, _cmd: Sel) -> f64 {`
- L365: `pub(crate) extern "C" fn nsscreen_localized_name(_this: Id, _cmd: Sel) -> Id {`
- L371: `pub(crate) extern "C" fn nsscreen_screens(cls: Id, _cmd: Sel) -> Id {`
- L378: `pub(crate) extern "C" fn nsscreen_device_description(_this: Id, _cmd: Sel) -> Id {`
- L401: `pub(crate) fn register_nsscreen() {`

### `crates/appkit/src/event_loop.rs` (1 functions)

- L3: `pub extern "C" fn nsapp_run(this: Id, _cmd: Sel) {`

### `crates/appkit/src/file_panel.rs` (29 functions)

- L43: `fn new(is_save: bool) -> Self {`
- L59: `fn panels() -> &'static Mutex<HashMap<usize, PanelState>> {`
- L64: `fn with_panel<R>(this: Id, f: impl FnOnce(&mut PanelState) -> R) -> Option<R> {`
- L72: `fn nsurl_path_string(url: Id) -> Option<String> {`
- L95: `fn path_to_nsurl(path: &str) -> Id {`
- L109: `fn build_kdialog_args(state: &PanelState) -> Vec<String> {`
- L144: `fn build_zenity_args(state: &PanelState) -> Vec<String> {`
- L173: `fn run_linux_file_dialog(state: &PanelState) -> Option<Vec<String>> {`
- L208: `extern "C" fn open_panel_factory(cls: Id, _cmd: Sel) -> Id {`
- L218: `extern "C" fn save_panel_factory(cls: Id, _cmd: Sel) -> Id {`
- L228: `extern "C" fn panel_init(this: Id, _cmd: Sel) -> Id {`
- L233: `extern "C" fn panel_set_allows_multiple(this: Id, _cmd: Sel, v: bool) {`
- L236: `extern "C" fn panel_set_can_choose_dirs(this: Id, _cmd: Sel, v: bool) {`
- L239: `extern "C" fn panel_set_can_choose_files(this: Id, _cmd: Sel, v: bool) {`
- L242: `extern "C" fn panel_set_can_create_dirs(this: Id, _cmd: Sel, v: bool) {`
- L245: `extern "C" fn panel_set_directory_url(this: Id, _cmd: Sel, url: Id) {`
- L249: `extern "C" fn panel_set_prompt(this: Id, _cmd: Sel, prompt: Id) {`
- L253: `extern "C" fn panel_set_message(this: Id, _cmd: Sel, msg: Id) {`
- L257: `extern "C" fn panel_set_name_field(this: Id, _cmd: Sel, name: Id) {`
- L261: `extern "C" fn panel_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L262: `extern "C" fn panel_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}`
- L264: `extern "C" fn panel_run_modal(this: Id, _cmd: Sel) -> isize {`
- L275: `extern "C" fn panel_begin_sheet_modal(`
- L291: `extern "C" fn panel_begin_with_handler(this: Id, cmd: Sel, completion_handler: *mut c_void) {`
- L295: `extern "C" fn panel_url(this: Id, _cmd: Sel) -> Id {`
- L303: `extern "C" fn panel_urls(this: Id, _cmd: Sel) -> Id {`
- L322: `extern "C" fn panel_description(_this: Id, _cmd: Sel) -> Id {`
- L329: `pub fn register_file_panel_classes() {`
- L405: `fn builds_kdialog_and_zenity_args_for_files_and_dirs() {`

### `crates/appkit/src/flutter_runloop.rs` (11 functions)

- L40: `fn queue() -> &'static Mutex<VecDeque<Task>> {`
- L45: `fn enqueue(block: Id, delay_secs: f64) {`
- L78: `pub fn flush_pending_tasks() -> usize {`
- L106: `pub fn has_pending_tasks() -> bool {`
- L112: `extern "C" fn run_loop_token(_cls: Id, _cmd: Sel) -> Id {`
- L122: `extern "C" fn run_loop_ensure_initialized(_cls: Id, _cmd: Sel) {}`
- L124: `extern "C" fn run_loop_perform_block(this: Id, _cmd: Sel, block: Id) {`
- L129: `extern "C" fn run_loop_perform_after_delay(this: Id, _cmd: Sel, delay: f64, block: Id) {`
- L134: `extern "C" fn run_loop_poll_once(this: Id, _cmd: Sel) {`
- L142: `pub fn install_flutter_runloop_overrides() {`
- L206: `pub fn queue_is_empty() -> bool {`

### `crates/appkit/src/hosting.rs` (10 functions)

- L13: `fn needs_redraw(&self) -> bool;`
- L15: `fn paint(&self, fb: &mut Framebuffer);`
- L17: `fn on_click(&self, _x: f64, _y: f64) -> bool {`
- L21: `fn on_pointer_move(&self, _x: f64, _y: f64) -> bool {`
- L25: `fn on_scroll(&self, _delta_y: f64) -> bool {`
- L29: `fn on_key_down(&self, _key_code: u16, _chars: &str, _modifier_flags: u64) -> bool {`
- L34: `fn adapters() -> &'static Mutex<HashMap<usize, Arc<dyn HostingViewAdapter>>> {`
- L40: `pub fn register_hosting_view_adapter(view_id: usize, adapter: Arc<dyn HostingViewAdapter>) {`
- L50: `pub fn get_hosting_view_adapter(view_id: usize) -> Option<Arc<dyn HostingViewAdapter>> {`
- L58: `pub fn unregister_hosting_view_adapter(view_id: usize) {`

### `crates/appkit/src/lib.rs` (86 functions)

- L104: `fn state() -> &'static Mutex<AppKitState> {`
- L121: `pub fn set_auto_close_after_frames(frames: Option<u32>) {`
- L130: `pub fn bundle_title() -> Option<String> {`
- L136: `pub fn ensure_appkit_initialized() {`
- L152: `extern "C" fn nswindow_init(`
- L180: `extern "C" fn nswindow_set_title(this: Id, _cmd: Sel, title: Id) {`
- L189: `fn default_view_state(frame: CGRect) -> ViewState {`
- L207: `fn find_event_target(`
- L237: `fn walk_hit(view: usize, pt: CGPoint, depth: usize, check_bounds: bool) -> Vec<usize> {`
- L301: `fn sync_layer_frame(layer: usize, size: CGSize) {`
- L315: `fn propagate_view_frame(view_id: usize, new_frame: CGRect, is_root: bool) {`
- L381: `extern "C" fn nswindow_set_content_view(this: Id, _cmd: Sel, view: Id) {`
- L448: `extern "C" fn nswindow_content_view(this: Id, _cmd: Sel) -> Id {`
- L460: `extern "C" fn nswindow_make_key_and_order_front(this: Id, _cmd: Sel, _sender: Id) {`
- L472: `extern "C" fn nswindow_order_front_regardless(this: Id, _cmd: Sel) {`
- L498: `extern "C" fn nswindow_center(_this: Id, _cmd: Sel) {}`
- L500: `extern "C" fn nswindow_close(this: Id, _cmd: Sel) {`
- L509: `extern "C" fn nswindow_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {`
- L517: `extern "C" fn nswindow_frame(this: Id, _cmd: Sel) -> CGRect {`
- L525: `extern "C" fn nswindow_set_frame_display(this: Id, _cmd: Sel, frame: CGRect, _display: bool) {`
- L548: `extern "C" fn nswindow_set_content_view_controller(this: Id, _cmd: Sel, vc: Id) {`
- L572: `extern "C" fn nswindow_content_view_controller(this: Id, _cmd: Sel) -> Id {`
- L584: `extern "C" fn nswindow_scale_factor(_this: Id, _cmd: Sel) -> f64 {`
- L588: `extern "C" fn nswindow_screen(_this: Id, _cmd: Sel) -> Id {`
- L596: `extern "C" fn nswindow_make_first_responder(this: Id, _cmd: Sel, resp: Id) -> bool {`
- L604: `extern "C" fn nswindow_first_responder(this: Id, _cmd: Sel) -> Id {`
- L615: `extern "C" fn nswindow_window_number(_this: Id, _cmd: Sel) -> isize {`
- L618: `extern "C" fn nswindow_convert_point_screen(_this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {`
- L621: `extern "C" fn nswindow_convert_rect_screen(_this: Id, _cmd: Sel, r: CGRect) -> CGRect {`
- L624: `extern "C" fn nswindow_false(_this: Id, _cmd: Sel) -> bool {`
- L627: `extern "C" fn nswindow_true(_this: Id, _cmd: Sel) -> bool {`
- L630: `extern "C" fn nswindow_true_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {`
- L633: `extern "C" fn nswindow_false_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {`
- L636: `extern "C" fn nswindow_noop(_this: Id, _cmd: Sel) {}`
- L637: `extern "C" fn nswindow_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L638: `extern "C" fn nswindow_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}`
- L639: `extern "C" fn nswindow_noop_size(_this: Id, _cmd: Sel, _size: CGSize) {}`
- L640: `extern "C" fn nspasteboard_general(cls: Id, _cmd: Sel) -> Id {`
- L645: `fn register_nswindow() {`
- L811: `extern "C" fn nsview_init_with_frame(this: Id, _cmd: Sel, frame: CGRect) -> Id {`
- L819: `extern "C" fn nsview_frame(this: Id, _cmd: Sel) -> CGRect {`
- L827: `extern "C" fn nsview_bounds(this: Id, _cmd: Sel) -> CGRect {`
- L842: `extern "C" fn nsview_set_frame(this: Id, _cmd: Sel, frame: CGRect) {`
- L846: `extern "C" fn nsview_set_frame_size(this: Id, _cmd: Sel, size: CGSize) {`
- L855: `extern "C" fn nsview_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {`
- L865: `extern "C" fn nsview_set_bounds(this: Id, _cmd: Sel, bounds: CGRect) {`
- L875: `extern "C" fn nsview_set_autoresizing_mask(this: Id, _cmd: Sel, mask: usize) {`
- L885: `extern "C" fn nsview_autoresizing_mask(this: Id, _cmd: Sel) -> usize {`
- L897: `extern "C" fn nsview_subviews(this: Id, _cmd: Sel) -> Id {`
- L922: `extern "C" fn nsview_add_subview(this: Id, _cmd: Sel, subview: Id) {`
- L972: `extern "C" fn nsview_set_identifier(this: Id, _cmd: Sel, identifier: Id) {`
- L987: `extern "C" fn nsview_identifier(this: Id, _cmd: Sel) -> Id {`
- L1004: `extern "C" fn nsview_set_wants_layer(this: Id, _cmd: Sel, flag: bool) {`
- L1014: `extern "C" fn nsview_wants_layer(this: Id, _cmd: Sel) -> bool {`
- L1022: `extern "C" fn nsview_set_layer(this: Id, _cmd: Sel, layer: Id) {`
- L1044: `extern "C" fn nsview_make_backing_layer(_this: Id, _cmd: Sel) -> Id {`
- L1053: `extern "C" fn nsview_layer(this: Id, _cmd: Sel) -> Id {`
- L1076: `extern "C" fn nsview_window(this: Id, _cmd: Sel) -> Id {`
- L1090: `extern "C" fn nsview_superview(this: Id, _cmd: Sel) -> Id {`
- L1101: `fn nsview_origin_in_window(view: usize) -> CGPoint {`
- L1121: `extern "C" fn nsview_is_flipped(_this: Id, _cmd: Sel) -> bool {`
- L1125: `fn view_is_flipped(view: usize) -> bool {`
- L1138: `fn view_size(view: usize) -> CGSize {`
- L1153: `extern "C" fn nsview_convert_point_from_view(`
- L1190: `extern "C" fn nsview_convert_point_to_view(`
- L1229: `extern "C" fn nsview_hit_test(this: Id, _cmd: Sel, pt: CGPoint) -> Id {`
- L1263: `extern "C" fn nsview_next_responder(this: Id, _cmd: Sel) -> Id {`
- L1282: `extern "C" fn nsview_accepts_first_responder(_this: Id, _cmd: Sel) -> bool {`
- L1285: `extern "C" fn nsview_draw_rect(_this: Id, _cmd: Sel, _dirty: CGRect) {}`
- L1286: `extern "C" fn nsview_set_needs_display(_this: Id, _cmd: Sel, _flag: bool) {}`
- L1287: `extern "C" fn nsview_noop_arg(_this: Id, _cmd: Sel, _arg: usize) {}`
- L1288: `extern "C" fn nsview_convert_rect_to_backing(_this: Id, _cmd: Sel, rect: CGRect) -> CGRect {`
- L1291: `extern "C" fn nsview_convert_point_backing(this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {`
- L1302: `extern "C" fn nsview_noop_ret_nil(_this: Id, _cmd: Sel) -> Id {`
- L1306: `extern "C" fn nsview_set_alpha_value(_this: Id, _cmd: Sel, _alpha: f64) {}`
- L1308: `pub(crate) fn lookup_color_rgba(color_id: usize) -> Option<(u8, u8, u8, u8)> {`
- L1321: `pub(crate) fn register_subview_link(parent_id: usize, subview_id: usize) {`
- L1342: `pub(crate) fn set_single_subview(parent_id: usize, child_id: usize) {`
- L1378: `extern "C" fn nsview_set_hidden(this: Id, _cmd: Sel, hidden: bool) {`
- L1382: `extern "C" fn nsview_is_hidden(this: Id, _cmd: Sel) -> bool {`
- L1386: `extern "C" fn nsview_remove_from_superview(this: Id, _cmd: Sel) {`
- L1421: `extern "C" fn nsview_add_subview_pos(this: Id, cmd: Sel, subview: Id, _place: isize, _rel: Id) {`
- L1425: `fn register_nsview() {`
- L1579: `pub fn resolve_appkit_symbol(symbol_name: &str) -> Option<usize> {`
- L1598: `extern "C" fn ns_rect_fill(rect: CGRect) {`
- L1616: `fn registers_appkit_classes_and_window_state() {`

### `crates/appkit/src/nib_loader.rs` (6 functions)

- L23: `fn main_bundle_dir() -> Option<PathBuf> {`
- L42: `fn extract_plist_string(xml: &str, key: &str) -> Option<String> {`
- L51: `fn is_ascii_ident_byte(b: u8) -> bool {`
- L55: `fn extract_nib_class_candidates(bytes: &[u8]) -> Vec<String> {`
- L78: `fn class_inherits_from(mut cls: *mut ObjcClass, target_name: &str) -> bool {`
- L96: `pub fn load_main_nib_if_present(app: Id) -> Option<String> {`

### `crates/appkit/src/pasteboard.rs` (20 functions)

- L28: `fn default() -> Self {`
- L38: `fn pb_state() -> &'static Mutex<PasteboardState> {`
- L43: `fn normalize_type(raw: &str) -> &str {`
- L50: `fn read_wayland_text() -> Option<String> {`
- L69: `fn write_wayland_text(text: &str) {`
- L92: `fn read_x11_text() -> Option<String> {`
- L125: `fn write_x11_text(text: &str) {`
- L155: `fn read_host_text() -> Option<String> {`
- L163: `fn write_host_text(text: &str) {`
- L172: `pub fn poll_host_clipboard() {`
- L198: `pub fn set_text_internal(pb_type: &str, text: &str, mirror_host: bool) {`
- L214: `pub fn get_text_internal(pb_type: &str) -> Option<String> {`
- L223: `pub extern "C" fn nspasteboard_change_count(_this: Id, _cmd: Sel) -> isize {`
- L228: `pub extern "C" fn nspasteboard_clear(_this: Id, _cmd: Sel) -> isize {`
- L237: `pub extern "C" fn nspasteboard_set_str(_this: Id, _cmd: Sel, s: Id, pb_type: Id) -> bool {`
- L246: `pub extern "C" fn nspasteboard_string_for_type(_this: Id, _cmd: Sel, pb_type: Id) -> Id {`
- L254: `pub extern "C" fn nspasteboard_data_for_type(_this: Id, _cmd: Sel, pb_type: Id) -> Id {`
- L269: `pub extern "C" fn nspasteboard_types(_this: Id, _cmd: Sel) -> Id {`
- L280: `pub extern "C" fn nspasteboard_write_objects(_this: Id, _cmd: Sel, _objs: Id) -> bool {`
- L292: `fn pasteboard_stores_and_reads_utf8_text() {`

### `crates/appkit/src/quartzcore.rs` (156 functions)

- L21: `fn split_item_vcs() -> &'static Mutex<HashMap<usize, usize>> {`
- L26: `fn split_vc_items() -> &'static Mutex<HashMap<usize, Vec<usize>>> {`
- L31: `fn split_vc_views() -> &'static Mutex<HashMap<usize, usize>> {`
- L36: `extern "C" fn split_item_with_vc(cls: Id, _cmd: Sel, vc: Id) -> Id {`
- L52: `extern "C" fn split_item_vc(this: Id, _cmd: Sel) -> Id {`
- L60: `extern "C" fn split_vc_add_item(this: Id, _cmd: Sel, item: Id) {`
- L80: `fn attach_split_item_pane(root_view: usize, item_id: usize) {`
- L98: `extern "C" fn split_vc_view(this: Id, _cmd: Sel) -> Id {`
- L128: `extern "C" fn stack_spacing(this: Id, _cmd: Sel) -> f64 {`
- L132: `extern "C" fn ctrl_set_frame(this: Id, _cmd: Sel, frame: unloved_coregraphics::CGRect) {`
- L136: `extern "C" fn ctrl_add_subview_pos(this: Id, _cmd: Sel, subview: Id, _place: isize, _rel: Id) {`
- L140: `extern "C" fn scroll_set_document_view(this: Id, _cmd: Sel, doc: Id) {`
- L159: `fn tab_items_map() -> &'static Mutex<HashMap<usize, TabViewItemState>> {`
- L164: `fn tab_views_map() -> &'static Mutex<HashMap<usize, TabViewState>> {`
- L169: `fn tab_view_sync_active_child(tab_view_id: usize) {`
- L185: `extern "C" fn tab_item_set_label(this: Id, _cmd: Sel, label: Id) {`
- L192: `extern "C" fn tab_item_label(this: Id, _cmd: Sel) -> Id {`
- L201: `extern "C" fn tab_item_set_view(this: Id, _cmd: Sel, view: Id) {`
- L223: `extern "C" fn tab_item_view(this: Id, _cmd: Sel) -> Id {`
- L231: `extern "C" fn tab_view_add_item(this: Id, _cmd: Sel, item: Id) {`
- L251: `extern "C" fn tab_view_select_at_index(this: Id, _cmd: Sel, index: isize) {`
- L275: `extern "C" fn tab_view_select_item(this: Id, _cmd: Sel, item: Id) {`
- L287: `extern "C" fn tab_view_selected_item(this: Id, _cmd: Sel) -> Id {`
- L298: `extern "C" fn tab_view_index_of_item(this: Id, _cmd: Sel, item: Id) -> isize {`
- L312: `extern "C" fn tab_view_count(this: Id, _cmd: Sel) -> isize {`
- L320: `extern "C" fn seg_select_with_tag(this: Id, _cmd: Sel, tag: isize) {`
- L324: `extern "C" fn seg_selected_segment(this: Id, _cmd: Sel) -> isize {`
- L328: `extern "C" fn seg_set_selected_segment(this: Id, _cmd: Sel, idx: isize) {`
- L332: `extern "C" fn popover_set_content_vc(_this: Id, _cmd: Sel, _vc: Id) {}`
- L334: `extern "C" fn objc_init_with_arg(this: Id, _cmd: Sel, _arg: Id) -> Id {`
- L338: `extern "C" fn objc_init_with_two_args(this: Id, _cmd: Sel, _a: Id, _b: Sel) -> Id {`
- L342: `extern "C" fn bg_scheduler_schedule_with_block(`
- L349: `fn font_sizes() -> &'static Mutex<HashMap<usize, f64>> {`
- L354: `extern "C" fn ctrl_set_font(this: Id, _cmd: Sel, font: Id) {`
- L365: `extern "C" fn objc_noop_f64_arg(_this: Id, _cmd: Sel, _val: f64) {}`
- L369: `fn cf_str_arg(id: Id) -> Option<String> {`
- L376: `fn cf_array_ids(arr: Id) -> Vec<usize> {`
- L388: `extern "C" fn stack_add_arranged(this: Id, _cmd: Sel, view: Id) {`
- L401: `extern "C" fn stack_insert_arranged(this: Id, _cmd: Sel, view: Id, idx: usize) {`
- L414: `extern "C" fn stack_remove_arranged(this: Id, _cmd: Sel, view: Id) {`
- L420: `extern "C" fn stack_arranged_subviews(this: Id, _cmd: Sel) -> Id {`
- L438: `extern "C" fn stack_set_orientation(this: Id, _cmd: Sel, orientation: usize) {`
- L442: `extern "C" fn stack_set_spacing(this: Id, _cmd: Sel, spacing: f64) {`
- L446: `extern "C" fn stack_set_edge_insets(this: Id, _cmd: Sel, insets: NsEdgeInsets) {`
- L452: `extern "C" fn view_edge_insets_real(this: Id, _cmd: Sel) -> NsEdgeInsets {`
- L462: `extern "C" fn stack_with_views(cls: Id, _cmd: Sel, views: Id) -> Id {`
- L470: `extern "C" fn grid_add_row(this: Id, _cmd: Sel, views: Id) -> Id {`
- L479: `extern "C" fn grid_number_of_rows(this: Id, _cmd: Sel) -> usize {`
- L485: `extern "C" fn ctrl_set_title(this: Id, _cmd: Sel, title: Id) {`
- L490: `extern "C" fn ctrl_title(this: Id, _cmd: Sel) -> Id {`
- L497: `extern "C" fn ctrl_set_string_value(this: Id, _cmd: Sel, val: Id) {`
- L502: `extern "C" fn ctrl_string_value(this: Id, _cmd: Sel) -> Id {`
- L509: `extern "C" fn ctrl_set_target(this: Id, _cmd: Sel, target: Id) {`
- L513: `extern "C" fn ctrl_set_action(this: Id, _cmd: Sel, action: Sel) {`
- L517: `extern "C" fn ctrl_set_state(this: Id, _cmd: Sel, state: isize) {`
- L521: `extern "C" fn ctrl_state(this: Id, _cmd: Sel) -> isize {`
- L525: `extern "C" fn ctrl_set_tag(this: Id, _cmd: Sel, tag: isize) {`
- L529: `extern "C" fn ctrl_tag(this: Id, _cmd: Sel) -> isize {`
- L533: `extern "C" fn ctrl_set_enabled(this: Id, _cmd: Sel, enabled: bool) {`
- L537: `extern "C" fn ctrl_is_enabled(this: Id, _cmd: Sel) -> bool {`
- L541: `extern "C" fn ctrl_set_alignment(this: Id, _cmd: Sel, align: usize) {`
- L545: `extern "C" fn ctrl_set_text_color(this: Id, _cmd: Sel, color: Id) {`
- L550: `extern "C" fn ctrl_set_bg_color(this: Id, _cmd: Sel, color: Id) {`
- L555: `extern "C" fn ctrl_set_hidden(this: Id, _cmd: Sel, hidden: bool) {`
- L559: `extern "C" fn layer_set_bg_color(this: Id, _cmd: Sel, color: Id) {`
- L564: `extern "C" fn layer_set_corner_radius(this: Id, _cmd: Sel, radius: f64) {`
- L568: `extern "C" fn button_with_title_target_action(`
- L585: `extern "C" fn text_field_label_with_string(cls: Id, _cmd: Sel, s: Id) -> Id {`
- L594: `extern "C" fn text_field_wrapping_label_with_string(cls: Id, _cmd: Sel, s: Id) -> Id {`
- L604: `extern "C" fn segmented_with_labels(`
- L665: `pub extern "C" fn ca_current_media_time() -> f64 {`
- L675: `pub extern "C" fn ca_transform3d_make_translation(tx: f64, ty: f64, tz: f64) -> CATransform3D {`
- L683: `pub extern "C" fn ca_transform3d_get_affine(t: CATransform3D) -> CGAffineTransform {`
- L694: `pub extern "C" fn ca_transform3d_concat(a: CATransform3D, b: CATransform3D) -> CATransform3D {`
- L802: `fn appkit_constants() -> &'static HashMap<&'static str, usize> {`
- L814: `extern "C" fn objc_noop_void(_this: Id, _cmd: Sel) {}`
- L815: `extern "C" fn objc_noop_id(_this: Id, _cmd: Sel) -> Id {`
- L819: `fn vc_views() -> &'static Mutex<HashMap<usize, usize>> {`
- L824: `extern "C" fn nsvc_init(this: Id, _cmd: Sel) -> Id {`
- L837: `extern "C" fn nsvc_init_with_nib(this: Id, _cmd: Sel, _nib: Id, _bundle: Id) -> Id {`
- L841: `extern "C" fn nsvc_load_view(this: Id, _cmd: Sel) {`
- L854: `extern "C" fn nsvc_view(this: Id, _cmd: Sel) -> Id {`
- L876: `extern "C" fn nsvc_set_view(this: Id, _cmd: Sel, view: Id) {`
- L891: `extern "C" fn nstracking_area_init(`
- L902: `pub extern "C" fn appkit_nsbeep() {}`
- L904: `pub extern "C" fn appkit_accessibility_post_notification(_element: Id, _notification: Id) {}`
- L905: `pub extern "C" fn appkit_accessibility_post_notification_user_info(`
- L911: `pub extern "C" fn appkit_accessibility_role_description(role: Id, _subrole: Id) -> Id {`
- L914: `pub extern "C" fn appkit_accessibility_unignored_ancestor(element: Id) -> Id {`
- L918: `extern "C" fn nsvc_is_view_loaded(this: Id, _cmd: Sel) -> bool {`
- L942: `fn default() -> Self {`
- L963: `fn event_store() -> &'static Mutex<HashMap<usize, EventState>> {`
- L968: `fn mouse_loc_store() -> &'static Mutex<(f64, f64)> {`
- L974: `pub fn set_mouse_location(x: f64, y: f64) {`
- L981: `pub fn create_nsevent(state: EventState) -> Id {`
- L995: `extern "C" fn nsevent_mouse_location(_cls: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {`
- L1000: `extern "C" fn nsevent_type(this: Id, _cmd: Sel) -> usize {`
- L1008: `extern "C" fn nsevent_location_in_window(this: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {`
- L1016: `extern "C" fn nsevent_window(this: Id, _cmd: Sel) -> Id {`
- L1024: `extern "C" fn nsevent_window_number(this: Id, _cmd: Sel) -> isize {`
- L1032: `extern "C" fn nsevent_timestamp(this: Id, _cmd: Sel) -> f64 {`
- L1043: `extern "C" fn nsevent_modifier_flags(this: Id, _cmd: Sel) -> u64 {`
- L1051: `extern "C" fn nsevent_button_number(this: Id, _cmd: Sel) -> isize {`
- L1059: `extern "C" fn nsevent_click_count(this: Id, _cmd: Sel) -> isize {`
- L1067: `extern "C" fn nsevent_scrolling_delta_x(this: Id, _cmd: Sel) -> f64 {`
- L1075: `extern "C" fn nsevent_scrolling_delta_y(this: Id, _cmd: Sel) -> f64 {`
- L1083: `extern "C" fn nsevent_has_precise_scroll(this: Id, _cmd: Sel) -> bool {`
- L1094: `extern "C" fn nsevent_key_code(this: Id, _cmd: Sel) -> u16 {`
- L1102: `extern "C" fn nsevent_characters(this: Id, _cmd: Sel) -> Id {`
- L1111: `extern "C" fn nsevent_characters_no_mods(this: Id, _cmd: Sel) -> Id {`
- L1123: `extern "C" fn nsevent_is_repeat(this: Id, _cmd: Sel) -> bool {`
- L1131: `extern "C" fn nsevent_zero_usize(_this: Id, _cmd: Sel) -> usize {`
- L1135: `extern "C" fn nsevent_zero_f64(_this: Id, _cmd: Sel) -> f64 {`
- L1139: `extern "C" fn nsevent_add_local_monitor(_cls: Id, _cmd: Sel, _mask: u64, _handler: Id) -> Id {`
- L1143: `extern "C" fn nsevent_enter_exit_event(`
- L1166: `extern "C" fn objc_singleton(cls: Id, _cmd: Sel) -> Id {`
- L1170: `extern "C" fn objc_ret_false(_this: Id, _cmd: Sel) -> bool {`
- L1174: `extern "C" fn objc_alloc_init_self(cls: Id, _cmd: Sel) -> Id {`
- L1178: `extern "C" fn nsrunningapp_localized_name(_this: Id, _cmd: Sel) -> Id {`
- L1192: `extern "C" fn nsfilepromisereceiver_readable_dragged_types(_cls: Id, _cmd: Sel) -> Id {`
- L1219: `extern "C" fn calayer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {`
- L1232: `extern "C" fn calayer_get_contents_scale(this: Id, _cmd: Sel) -> f64 {`
- L1242: `extern "C" fn calayer_class_layer(cls: Id, _cmd: Sel) -> Id {`
- L1246: `extern "C" fn calayer_set_contents(this: Id, _cmd: Sel, contents: Id) {`
- L1259: `extern "C" fn calayer_get_contents(this: Id, _cmd: Sel) -> Id {`
- L1269: `extern "C" fn nsworkspace_notif_center(_this: Id, _cmd: Sel) -> Id {`
- L1296: `fn status_items() -> &'static Mutex<Vec<StatusItemState>> {`
- L1303: `pub fn status_bar_items() -> Vec<StatusItemState> {`
- L1307: `pub fn register_quartzcore_and_extended_appkit() {`
- L1552: `extern "C" fn nsfont_system_font(cls: Id, _cmd: Sel, size: f64) -> Id {`
- L1567: `extern "C" fn nsfont_system_font_weight(cls: Id, cmd: Sel, size: f64, _weight: f64) -> Id {`
- L1571: `extern "C" fn nsfont_with_name_size(cls: Id, cmd: Sel, _name: Id, size: f64) -> Id {`
- L1575: `extern "C" fn nsfont_family_name(_this: Id, _cmd: Sel) -> Id {`
- L1581: `extern "C" fn nsfont_font_name(_this: Id, _cmd: Sel) -> Id {`
- L1587: `extern "C" fn nsfont_point_size(this: Id, _cmd: Sel) -> f64 {`
- L1595: `extern "C" fn nsfont_ascender(_this: Id, _cmd: Sel) -> f64 {`
- L1599: `extern "C" fn nsfont_descender(_this: Id, _cmd: Sel) -> f64 {`
- L1603: `extern "C" fn nsfont_leading(_this: Id, _cmd: Sel) -> f64 {`
- L1607: `extern "C" fn nstextview_init_with_frame(`
- L1615: `extern "C" fn nstextinput_init_with_client(this: Id, _cmd: Sel, _client: Id) -> Id {`
- L1619: `extern "C" fn ns_noop_bool_arg(_this: Id, _cmd: Sel, _val: bool) {}`
- L1662: `extern "C" fn nsstatusbar_system(cls: Id, _cmd: Sel) -> Id {`
- L1666: `extern "C" fn nsstatusbar_item(_this: Id, _cmd: Sel, length: f64) -> Id {`
- L1685: `extern "C" fn nsstatusbar_remove_item(_this: Id, _cmd: Sel, item: Id) {`
- L1691: `extern "C" fn nsstatusitem_button(this: Id, _cmd: Sel) -> Id {`
- L1704: `extern "C" fn nsstatusitem_set_menu(this: Id, _cmd: Sel, menu: Id) {`
- L1712: `extern "C" fn nsstatusitem_set_visible(this: Id, _cmd: Sel, visible: bool) {`
- L1720: `extern "C" fn nsimage_alloc_ret(cls: Id, _cmd: Sel, _arg: Id) -> Id {`
- L1723: `extern "C" fn nsimage_init_ret(this: Id, _cmd: Sel, _arg: Id) -> Id {`
- L1726: `extern "C" fn nsimage_size(_this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {`
- L1732: `extern "C" fn nsimage_set_size(_this: Id, _cmd: Sel, _size: unloved_coregraphics::CGSize) {}`
- L1807: `extern "C" fn nsstatusitem_set_length(this: Id, _cmd: Sel, length: f64) {`
- L1849: `extern "C" fn nspanel_standard_button(_this: Id, _cmd: Sel, _btn: usize) -> Id {`
- L1852: `extern "C" fn nspanel_set_size(_this: Id, _cmd: Sel, _sz: unloved_coregraphics::CGSize) {}`
- L1853: `extern "C" fn nspanel_set_point(_this: Id, _cmd: Sel, _pt: unloved_coregraphics::CGPoint) {}`
- L2558: `pub fn resolve_quartzcore_or_extended_appkit(normalized: &str) -> Option<usize> {`

### `crates/appkit/src/state.rs` (4 functions)

- L56: `pub(crate) fn state() -> &'static Mutex<AppKitState> {`
- L73: `pub fn set_auto_close_after_frames(frames: Option<u32>) {`
- L81: `pub fn bundle_title() -> Option<String> {`
- L85: `pub fn ensure_appkit_initialized() {`

### `crates/appkit/src/view.rs` (44 functions)

- L5: `pub(crate) extern "C" fn nsview_init_with_frame(this: Id, _cmd: Sel, frame: CGRect) -> Id {`
- L13: `pub(crate) extern "C" fn nsview_frame(this: Id, _cmd: Sel) -> CGRect {`
- L21: `pub(crate) extern "C" fn nsview_bounds(this: Id, _cmd: Sel) -> CGRect {`
- L36: `pub(crate) extern "C" fn nsview_set_frame(this: Id, _cmd: Sel, frame: CGRect) {`
- L40: `pub(crate) extern "C" fn nsview_set_frame_size(this: Id, _cmd: Sel, size: CGSize) {`
- L49: `pub(crate) extern "C" fn nsview_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {`
- L59: `pub(crate) extern "C" fn nsview_set_bounds(this: Id, _cmd: Sel, bounds: CGRect) {`
- L69: `pub(crate) extern "C" fn nsview_set_autoresizing_mask(this: Id, _cmd: Sel, mask: usize) {`
- L79: `pub(crate) extern "C" fn nsview_autoresizing_mask(this: Id, _cmd: Sel) -> usize {`
- L91: `pub(crate) extern "C" fn nsview_subviews(this: Id, _cmd: Sel) -> Id {`
- L116: `pub(crate) extern "C" fn nsview_add_subview(this: Id, _cmd: Sel, subview: Id) {`
- L166: `pub(crate) extern "C" fn nsview_set_identifier(this: Id, _cmd: Sel, identifier: Id) {`
- L181: `pub(crate) extern "C" fn nsview_identifier(this: Id, _cmd: Sel) -> Id {`
- L198: `pub(crate) extern "C" fn nsview_set_wants_layer(this: Id, _cmd: Sel, flag: bool) {`
- L208: `pub(crate) extern "C" fn nsview_wants_layer(this: Id, _cmd: Sel) -> bool {`
- L216: `pub(crate) extern "C" fn nsview_set_layer(this: Id, _cmd: Sel, layer: Id) {`
- L238: `pub(crate) extern "C" fn nsview_make_backing_layer(_this: Id, _cmd: Sel) -> Id {`
- L247: `pub(crate) extern "C" fn nsview_layer(this: Id, _cmd: Sel) -> Id {`
- L270: `pub(crate) extern "C" fn nsview_window(this: Id, _cmd: Sel) -> Id {`
- L284: `pub(crate) extern "C" fn nsview_superview(this: Id, _cmd: Sel) -> Id {`
- L295: `pub(crate) fn nsview_origin_in_window(view: usize) -> CGPoint {`
- L315: `pub(crate) extern "C" fn nsview_is_flipped(_this: Id, _cmd: Sel) -> bool {`
- L319: `pub(crate) fn view_is_flipped(view: usize) -> bool {`
- L332: `pub(crate) fn view_size(view: usize) -> CGSize {`
- L347: `pub(crate) extern "C" fn nsview_convert_point_from_view(`
- L384: `pub(crate) extern "C" fn nsview_convert_point_to_view(`
- L423: `pub(crate) extern "C" fn nsview_hit_test(this: Id, _cmd: Sel, pt: CGPoint) -> Id {`
- L457: `pub(crate) extern "C" fn nsview_next_responder(this: Id, _cmd: Sel) -> Id {`
- L476: `pub(crate) extern "C" fn nsview_accepts_first_responder(_this: Id, _cmd: Sel) -> bool {`
- L479: `pub(crate) extern "C" fn nsview_draw_rect(_this: Id, _cmd: Sel, _dirty: CGRect) {}`
- L480: `pub(crate) extern "C" fn nsview_set_needs_display(_this: Id, _cmd: Sel, _flag: bool) {}`
- L481: `pub(crate) extern "C" fn nsview_noop_arg(_this: Id, _cmd: Sel, _arg: usize) {}`
- L482: `pub(crate) extern "C" fn nsview_convert_rect_to_backing(_this: Id, _cmd: Sel, rect: CGRect) -> CGRect {`
- L485: `pub(crate) extern "C" fn nsview_convert_point_backing(this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {`
- L496: `pub(crate) extern "C" fn nsview_noop_ret_nil(_this: Id, _cmd: Sel) -> Id {`
- L500: `pub(crate) extern "C" fn nsview_set_alpha_value(_this: Id, _cmd: Sel, _alpha: f64) {}`
- L502: `pub(crate) fn lookup_color_rgba(color_id: usize) -> Option<(u8, u8, u8, u8)> {`
- L515: `pub(crate) fn register_subview_link(parent_id: usize, subview_id: usize) {`
- L536: `pub(crate) fn set_single_subview(parent_id: usize, child_id: usize) {`
- L572: `pub(crate) extern "C" fn nsview_set_hidden(this: Id, _cmd: Sel, hidden: bool) {`
- L576: `pub(crate) extern "C" fn nsview_is_hidden(this: Id, _cmd: Sel) -> bool {`
- L580: `pub(crate) extern "C" fn nsview_remove_from_superview(this: Id, _cmd: Sel) {`
- L615: `pub(crate) extern "C" fn nsview_add_subview_pos(this: Id, cmd: Sel, subview: Id, _place: isize, _rel: Id) {`
- L619: `pub(crate) fn register_nsview() {`

### `crates/appkit/src/view_renderer.rs` (27 functions)

- L27: `fn system_font_bytes() -> Option<&'static [u8]> {`
- L43: `fn system_font() -> Option<FontRef<'static>> {`
- L49: `pub fn mark_dirty() {`
- L54: `pub fn take_dirty() -> bool {`
- L104: `fn store() -> &'static Mutex<PropsStore> {`
- L115: `pub fn update_props(view_id: usize, f: impl FnOnce(&mut ViewProps)) {`
- L127: `pub fn get_props(view_id: usize) -> ViewProps {`
- L135: `pub fn bind_layer_to_view(layer_id: usize, view_id: usize) {`
- L143: `pub fn update_layer_props(layer_id: usize, f: impl FnOnce(&mut ViewProps)) {`
- L157: `pub fn class_name_of(obj: usize) -> String {`
- L173: `pub fn handle_click_by_title(title: &str) -> bool {`
- L226: `pub fn handle_click(x: f64, y: f64) -> bool {`
- L273: `pub fn describe_props(view_id: usize) -> String {`
- L305: `fn blend(dst: u32, c: Rgba, alpha_scale: f32) -> u32 {`
- L320: `fn fill_rect(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, c: Rgba) {`
- L338: `fn fill_rounded(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {`
- L382: `fn fill_rounded_bordered(`
- L406: `fn stroke_rounded(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {`
- L444: `fn measure_text(text: &str, size: f32) -> f64 {`
- L462: `fn draw_text(fb: &mut Framebuffer, text: &str, x: f64, y: f64, size: f32, c: Rgba) {`
- L496: `fn wrap_lines(text: &str, max_w: f64, size: f32) -> Vec<String> {`
- L526: `pub fn is_kind_of(obj: usize, target_name: &str) -> bool {`
- L550: `pub fn paint_view_tree(`
- L705: `fn find_first_text(`
- L729: `fn effective_children(view_id: usize, props: &ViewProps, subviews: &[usize]) -> Vec<usize> {`
- L753: `fn estimate_height(`
- L853: `fn paint_node(`

### `crates/appkit/src/window.rs` (35 functions)

- L5: `pub(crate) extern "C" fn nswindow_init(`
- L33: `pub(crate) extern "C" fn nswindow_set_title(this: Id, _cmd: Sel, title: Id) {`
- L42: `pub(crate) fn default_view_state(frame: CGRect) -> ViewState {`
- L60: `pub(crate) fn find_event_target(`
- L90: `fn walk_hit(view: usize, pt: CGPoint, depth: usize, check_bounds: bool) -> Vec<usize> {`
- L154: `pub(crate) fn sync_layer_frame(layer: usize, size: CGSize) {`
- L168: `pub(crate) fn propagate_view_frame(view_id: usize, new_frame: CGRect, is_root: bool) {`
- L234: `pub(crate) extern "C" fn nswindow_set_content_view(this: Id, _cmd: Sel, view: Id) {`
- L301: `pub(crate) extern "C" fn nswindow_content_view(this: Id, _cmd: Sel) -> Id {`
- L313: `pub(crate) extern "C" fn nswindow_make_key_and_order_front(this: Id, _cmd: Sel, _sender: Id) {`
- L325: `pub(crate) extern "C" fn nswindow_order_front_regardless(this: Id, _cmd: Sel) {`
- L351: `pub(crate) extern "C" fn nswindow_center(_this: Id, _cmd: Sel) {}`
- L353: `pub(crate) extern "C" fn nswindow_close(this: Id, _cmd: Sel) {`
- L362: `pub(crate) extern "C" fn nswindow_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {`
- L370: `pub(crate) extern "C" fn nswindow_frame(this: Id, _cmd: Sel) -> CGRect {`
- L378: `pub(crate) extern "C" fn nswindow_set_frame_display(this: Id, _cmd: Sel, frame: CGRect, _display: bool) {`
- L401: `pub(crate) extern "C" fn nswindow_set_content_view_controller(this: Id, _cmd: Sel, vc: Id) {`
- L425: `pub(crate) extern "C" fn nswindow_content_view_controller(this: Id, _cmd: Sel) -> Id {`
- L437: `pub(crate) extern "C" fn nswindow_scale_factor(_this: Id, _cmd: Sel) -> f64 {`
- L441: `pub(crate) extern "C" fn nswindow_screen(_this: Id, _cmd: Sel) -> Id {`
- L449: `pub(crate) extern "C" fn nswindow_make_first_responder(this: Id, _cmd: Sel, resp: Id) -> bool {`
- L457: `pub(crate) extern "C" fn nswindow_first_responder(this: Id, _cmd: Sel) -> Id {`
- L468: `pub(crate) extern "C" fn nswindow_window_number(_this: Id, _cmd: Sel) -> isize {`
- L471: `pub(crate) extern "C" fn nswindow_convert_point_screen(_this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {`
- L474: `pub(crate) extern "C" fn nswindow_convert_rect_screen(_this: Id, _cmd: Sel, r: CGRect) -> CGRect {`
- L477: `pub(crate) extern "C" fn nswindow_false(_this: Id, _cmd: Sel) -> bool {`
- L480: `pub(crate) extern "C" fn nswindow_true(_this: Id, _cmd: Sel) -> bool {`
- L483: `pub(crate) extern "C" fn nswindow_true_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {`
- L486: `pub(crate) extern "C" fn nswindow_false_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {`
- L489: `pub(crate) extern "C" fn nswindow_noop(_this: Id, _cmd: Sel) {}`
- L490: `pub(crate) extern "C" fn nswindow_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L491: `pub(crate) extern "C" fn nswindow_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}`
- L492: `pub(crate) extern "C" fn nswindow_noop_size(_this: Id, _cmd: Sel, _size: CGSize) {}`
- L493: `pub(crate) extern "C" fn nspasteboard_general(cls: Id, _cmd: Sel) -> Id {`
- L498: `pub(crate) fn register_nswindow() {`

## `cli`

### `crates/cli/src/bundle.rs` (5 functions)

- L21: `pub fn inspect_app_bundle(bundle_dir: &Path) -> Result<AppBundleInfo> {`
- L71: `fn resolve_main_executable(macos_dir: &Path, props: &BTreeMap<String, String>) -> Result<PathBuf> {`
- L101: `fn list_frameworks(frameworks_dir: &Path) -> Vec<String> {`
- L114: `pub(crate) fn parse_xml_plist_strings(xml: &str) -> BTreeMap<String, String> {`
- L153: `fn extracts_xml_plist_keys() {`

### `crates/cli/src/main.rs` (8 functions)

- L133: `fn main() -> Result<()> {`
- L185: `fn resolve_target(`
- L220: `fn print_dmg_header(info: &DmgInfo) {`
- L263: `fn cmd_inspect(`
- L349: `fn cmd_deps(target: &Path, app_name: Option<&str>) -> Result<()> {`
- L368: `fn cmd_compatibility(`
- L442: `fn cmd_run(target: &Path, app_name: Option<&str>, no_cache: bool, args: &[String]) -> Result<i32> {`
- L448: `fn cmd_system_info() {`

### `crates/cli/src/printer.rs` (6 functions)

- L13: `pub fn print_bundle_header(bundle: &AppBundleInfo) {`
- L42: `pub fn print_mach_file(target_label: &str, file: &MachFile, opts: &InspectOptions) {`
- L58: `fn print_fat_binary(target_label: &str, fat: &FatBinary, opts: &InspectOptions) {`
- L102: `fn print_image(image: &MachOImage, opts: &InspectOptions) {`
- L236: `pub fn print_dependencies(target_label: &str, file: &MachFile) {`
- L256: `fn print_image_deps(image: &MachOImage) {`

### `crates/cli/tests/cli_tests.rs` (7 functions)

- L7: `fn unloved_bin() -> &'static str {`
- L11: `fn temp_dir(name: &str) -> PathBuf {`
- L18: `fn minimal_x86_64_macho() -> Vec<u8> {`
- L55: `fn version_and_system_info_succeed() {`
- L74: `fn help_lists_implemented_commands_only() {`
- L89: `fn inspect_and_deps_work_on_binary_and_app_bundle() {`
- L154: `fn inspect_rejects_invalid_file_with_nonzero_exit() {`

## `configuration`

### `crates/configuration/src/lib.rs` (4 functions)

- L34: `pub fn from_toml_str(contents: &str) -> Result<Self, ConfigError> {`
- L39: `pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ConfigError> {`
- L79: `fn default() -> Self {`
- L111: `fn parses_default_and_custom_toml() {`

## `corefoundation`

### `crates/corefoundation/src/lib.rs` (124 functions)

- L103: `extern "C" fn nsnull_null(_cls: unloved_objc::Id, _cmd: unloved_objc::Sel) -> unloved_objc::Id {`
- L107: `pub fn cf_null_singleton() -> usize {`
- L148: `fn cf_classes() -> &'static CfClassTable {`
- L180: `fn cf_box_registry() -> &'static RwLock<HashSet<usize>> {`
- L186: `pub fn is_cf_object(cf: CFTypeRef) -> bool {`
- L191: `fn is_cf_box(cf: CFTypeRef) -> bool {`
- L201: `fn alloc_cf(isa: usize, type_id: CFTypeID, payload: CfPayload) -> CFTypeRef {`
- L217: `fn is_constant_cfstring(obj: CFTypeRef) -> bool {`
- L233: `pub fn cfstring_to_rust(cf: CFStringRef) -> Option<String> {`
- L266: `pub fn cfstring_from_str(s: &str) -> CFStringRef {`
- L278: `pub unsafe fn cf_payload_ref<'a>(cf: CFTypeRef) -> Option<&'a CfPayload> {`
- L290: `pub unsafe fn cf_payload_mut<'a>(cf: *mut c_void) -> Option<&'a mut CfPayload> {`
- L300: `pub extern "C" fn cf_retain(cf: CFTypeRef) -> CFTypeRef {`
- L317: `pub extern "C" fn cf_release(cf: CFTypeRef) {`
- L340: `pub extern "C" fn cf_get_type_id(cf: CFTypeRef) -> CFTypeID {`
- L357: `pub extern "C" fn cf_equal(cf1: CFTypeRef, cf2: CFTypeRef) -> u8 {`
- L367: `pub extern "C" fn cf_hash(cf: CFTypeRef) -> usize {`
- L382: `pub unsafe extern "C" fn cf_string_create_with_c_string(`
- L395: `pub extern "C" fn cf_string_get_length(the_string: CFStringRef) -> CFIndex {`
- L403: `pub unsafe extern "C" fn cf_string_get_c_string(`
- L427: `pub extern "C" fn cf_string_get_c_string_ptr(`
- L443: `pub fn bool_singleton(val: bool) -> CFBooleanRef {`
- L456: `pub extern "C" fn cf_boolean_get_value(boolean: CFBooleanRef) -> u8 {`
- L468: `pub unsafe extern "C" fn cf_number_create(`
- L495: `pub unsafe extern "C" fn cf_number_get_value(`
- L529: `pub unsafe extern "C" fn cf_array_create(`
- L547: `pub extern "C" fn cf_array_create_mutable(`
- L560: `pub extern "C" fn cf_array_get_count(array: CFArrayRef) -> CFIndex {`
- L571: `pub extern "C" fn cf_array_get_value_at_index(array: CFArrayRef, idx: CFIndex) -> *const c_void {`
- L582: `pub extern "C" fn cf_array_append_value(array: CFMutableArrayRef, value: *const c_void) {`
- L595: `pub extern "C" fn cf_dictionary_create_mutable(`
- L611: `fn cf_dict_key_string(key: CFTypeRef) -> Option<String> {`
- L632: `pub unsafe extern "C" fn cf_dictionary_create(`
- L660: `pub fn cf_dictionary_entries(dict: CFDictionaryRef) -> Vec<(String, usize)> {`
- L671: `pub extern "C" fn cf_dictionary_get_count(dict: CFDictionaryRef) -> CFIndex {`
- L682: `pub extern "C" fn cf_dictionary_get_value(dict: CFDictionaryRef, key: CFTypeRef) -> *const c_void {`
- L696: `pub extern "C" fn cf_dictionary_set_value(`
- L719: `pub extern "C" fn cf_dictionary_remove_value(dict: CFMutableDictionaryRef, key: CFTypeRef) {`
- L736: `pub extern "C" fn cf_dictionary_remove_all_values(dict: CFMutableDictionaryRef) {`
- L755: `pub unsafe extern "C" fn cf_data_create(`
- L768: `pub extern "C" fn cf_data_get_length(data: CFDataRef) -> CFIndex {`
- L775: `pub extern "C" fn cf_data_get_byte_ptr(data: CFDataRef) -> *const u8 {`
- L782: `pub extern "C" fn cf_url_create_with_file_system_path(`
- L792: `pub extern "C" fn cf_url_copy_file_system_path(url: CFURLRef, _path_style: c_int) -> CFStringRef {`
- L801: `pub fn set_main_bundle_path(path: impl Into<PathBuf>) {`
- L808: `pub extern "C" fn cf_bundle_get_main_bundle() -> CFBundleRef {`
- L823: `pub extern "C" fn cf_bundle_copy_bundle_url(bundle: CFBundleRef) -> CFURLRef {`
- L836: `pub extern "C" fn cf_run_loop_get_main() -> CFRunLoopRef {`
- L842: `pub extern "C" fn cf_run_loop_run() {`
- L852: `pub extern "C" fn cf_run_loop_stop(_rl: CFRunLoopRef) {`
- L862: `pub extern "C" fn cf_string_get_type_id() -> CFTypeID {`
- L865: `pub extern "C" fn cf_array_get_type_id() -> CFTypeID {`
- L868: `pub extern "C" fn cf_dictionary_get_type_id() -> CFTypeID {`
- L871: `pub extern "C" fn cf_data_get_type_id() -> CFTypeID {`
- L874: `pub extern "C" fn cf_number_get_type_id() -> CFTypeID {`
- L877: `pub extern "C" fn cf_boolean_get_type_id() -> CFTypeID {`
- L880: `pub extern "C" fn cf_date_get_type_id() -> CFTypeID {`
- L884: `pub extern "C" fn cf_allocator_create(_alloc: CFAllocatorRef, _ctx: *mut c_void) -> CFAllocatorRef {`
- L888: `pub extern "C" fn cf_autorelease(obj: CFTypeRef) -> CFTypeRef {`
- L892: `pub extern "C" fn cf_copy_description(obj: CFTypeRef) -> CFStringRef {`
- L899: `pub extern "C" fn cf_show(obj: CFTypeRef) {`
- L908: `pub extern "C" fn cf_absolute_time_get_current() -> f64 {`
- L915: `pub extern "C" fn cf_date_create(_alloc: CFAllocatorRef, at: f64) -> CFTypeRef {`
- L919: `pub extern "C" fn cf_date_get_absolute_time(date: CFTypeRef) -> f64 {`
- L926: `pub extern "C" fn cf_number_is_float_type(num: CFNumberRef) -> u8 {`
- L935: `pub unsafe extern "C" fn cf_string_create_with_bytes(`
- L951: `pub extern "C" fn cf_string_create_from_external_representation(`
- L986: `pub unsafe extern "C" fn cf_string_create_with_bytes_no_copy(`
- L1000: `pub unsafe extern "C" fn cf_string_create_with_c_string_no_copy(`
- L1014: `pub extern "C" fn cf_string_compare(a: CFStringRef, b: CFStringRef, _options: usize) -> CFIndex {`
- L1024: `pub extern "C" fn cf_string_get_character_at_index(the_string: CFStringRef, idx: CFIndex) -> u16 {`
- L1033: `pub extern "C" fn cf_string_get_maximum_size_for_encoding(`
- L1042: `pub unsafe extern "C" fn cf_string_get_bytes(`
- L1072: `pub unsafe extern "C" fn cf_data_create_with_bytes_no_copy(`
- L1082: `pub extern "C" fn cf_data_create_mutable(_alloc: CFAllocatorRef, capacity: CFIndex) -> *mut c_void {`
- L1089: `pub unsafe extern "C" fn cf_data_append_bytes(`
- L1104: `pub unsafe extern "C" fn cf_data_get_bytes(data: CFDataRef, range: CFRange, buffer: *mut u8) {`
- L1119: `pub extern "C" fn cf_array_apply_function(`
- L1135: `pub extern "C" fn cf_dictionary_add_value(`
- L1148: `pub unsafe extern "C" fn cf_dictionary_get_value_if_present(`
- L1167: `pub extern "C" fn cf_dictionary_apply_function(`
- L1182: `pub extern "C" fn cf_set_create_mutable(`
- L1196: `pub unsafe extern "C" fn cf_set_create(`
- L1215: `pub extern "C" fn cf_set_add_value(set: *mut c_void, value: CFTypeRef) {`
- L1224: `pub extern "C" fn cf_set_get_count(set: CFTypeRef) -> CFIndex {`
- L1231: `pub extern "C" fn cf_error_create(`
- L1247: `pub extern "C" fn cf_error_get_code(err: CFTypeRef) -> CFIndex {`
- L1254: `pub extern "C" fn cf_error_get_domain(err: CFTypeRef) -> CFStringRef {`
- L1261: `pub extern "C" fn cf_error_copy_description(err: CFTypeRef) -> CFStringRef {`
- L1270: `pub extern "C" fn cf_bundle_create(_alloc: CFAllocatorRef, url: CFURLRef) -> CFBundleRef {`
- L1282: `pub extern "C" fn cf_bundle_get_bundle_with_identifier(_id: CFStringRef) -> CFBundleRef {`
- L1286: `pub extern "C" fn cf_bundle_copy_resources_directory_url(bundle: CFBundleRef) -> CFURLRef {`
- L1297: `pub extern "C" fn cf_bundle_copy_private_frameworks_url(bundle: CFBundleRef) -> CFURLRef {`
- L1308: `pub extern "C" fn cf_bundle_copy_executable_url(bundle: CFBundleRef) -> CFURLRef {`
- L1321: `pub extern "C" fn cf_bundle_get_identifier(bundle: CFBundleRef) -> CFStringRef {`
- L1347: `pub extern "C" fn cf_bundle_get_info_dictionary(_bundle: CFBundleRef) -> CFDictionaryRef {`
- L1354: `pub extern "C" fn cf_attributed_string_create_mutable(`
- L1365: `pub extern "C" fn cf_run_loop_copy_current_mode(_rl: CFRunLoopRef) -> CFStringRef {`
- L1369: `pub extern "C" fn cf_run_loop_source_create(`
- L1381: `pub extern "C" fn cf_run_loop_item_invalidate(item: *mut c_void) {`
- L1387: `pub extern "C" fn cf_run_loop_noop() {}`
- L1389: `pub extern "C" fn cf_run_loop_contains() -> u8 {`
- L1393: `pub extern "C" fn cf_run_loop_run_in_mode(`
- L1404: `pub unsafe extern "C" fn cf_run_loop_perform_block(`
- L1415: `fn cf_default_mode_sym() -> usize {`
- L1422: `fn cf_common_modes_sym() -> usize {`
- L1429: `pub extern "C" fn cf_number_get_byte_size(_num: CFNumberRef) -> CFIndex {`
- L1433: `pub extern "C" fn cf_number_get_type(num: CFNumberRef) -> CFIndex {`
- L1442: `pub unsafe extern "C" fn cf_set_get_values(set: CFTypeRef, values: *mut CFTypeRef) {`
- L1453: `pub extern "C" fn cf_locale_copy_current() -> CFTypeRef {`
- L1457: `pub extern "C" fn cf_locale_get_identifier(locale: CFTypeRef) -> CFStringRef {`
- L1465: `pub extern "C" fn cf_locale_copy_preferred_languages() -> CFArrayRef {`
- L1470: `pub extern "C" fn cf_notification_center_get_local() -> *mut c_void {`
- L1475: `pub extern "C" fn cf_notification_center_noop() {}`
- L1477: `pub extern "C" fn cf_character_set_bitmap_rep(`
- L1485: `pub extern "C" fn cf_property_list_create_with_data(`
- L1497: `pub fn resolve_corefoundation_symbol(symbol_name: &str) -> Option<usize> {`
- L1702: `fn cf_const_str_slot(value: &'static str) -> usize {`
- L1712: `extern "C" fn cf_bundle_copy_info_dict_in_dir(_url: CFTypeRef) -> CFDictionaryRef {`
- L1716: `extern "C" fn cf_run_loop_observer_create_with_handler(`
- L1726: `extern "C" fn cf_string_convert_encoding_to_ns(encoding: u32) -> usize {`
- L1736: `extern "C" fn cf_string_convert_iana_to_encoding(name: CFTypeRef) -> u32 {`
- L1754: `fn cfstring_constant_and_heap_roundtrip() {`
- L1778: `fn cfarray_and_cfdictionary_store_values() {`

### `crates/corefoundation/src/runloop.rs` (29 functions)

- L86: `fn registry() -> &'static Mutex<GlobalRunLoopRegistry> {`
- L98: `pub fn is_runloop_handle(ptr: *const c_void) -> bool {`
- L103: `pub fn runloop_handle_type_id(ptr: *const c_void) -> usize {`
- L119: `fn alloc_runloop(is_main: bool) -> usize {`
- L138: `fn is_main_thread() -> bool {`
- L144: `fn main_runloop_id() -> usize {`
- L153: `fn current_runloop_id() -> usize {`
- L169: `fn get_runloop(id: usize) -> Option<Arc<RunLoopObj>> {`
- L173: `pub extern "C" fn rl_get_main() -> CFRunLoopRef {`
- L177: `pub extern "C" fn rl_get_current() -> CFRunLoopRef {`
- L181: `pub extern "C" fn rl_source_create(`
- L219: `pub extern "C" fn rl_source_signal(src_ptr: *mut c_void) {`
- L259: `pub extern "C" fn rl_source_invalidate(src_ptr: *mut c_void) {`
- L283: `pub extern "C" fn rl_timer_create(`
- L318: `pub extern "C" fn rl_timer_set_next_fire_date(timer_ptr: *mut c_void, fire_date: f64) {`
- L348: `pub extern "C" fn rl_timer_invalidate(timer_ptr: *mut c_void) {`
- L362: `pub extern "C" fn rl_add_source(rl_ptr: CFRunLoopRef, src_ptr: *mut c_void, mode: CFStringRef) {`
- L404: `pub extern "C" fn rl_remove_source(rl_ptr: CFRunLoopRef, src_ptr: *mut c_void, mode: CFStringRef) {`
- L439: `pub extern "C" fn rl_contains_source(`
- L453: `pub extern "C" fn rl_add_timer(rl_ptr: CFRunLoopRef, timer_ptr: *mut c_void, _mode: CFStringRef) {`
- L480: `pub extern "C" fn rl_remove_timer(`
- L508: `pub extern "C" fn rl_contains_timer(`
- L522: `pub extern "C" fn rl_wake_up(rl_ptr: CFRunLoopRef) {`
- L531: `pub extern "C" fn rl_stop(rl_ptr: CFRunLoopRef) {`
- L546: `fn fire_signaled_sources(rl: &Arc<RunLoopObj>) -> bool {`
- L576: `fn fire_expired_timers(rl: &Arc<RunLoopObj>) -> (bool, Option<Duration>) {`
- L623: `pub fn pump_main_runloop() {`
- L650: `pub extern "C" fn rl_run_in_mode(`
- L702: `pub extern "C" fn rl_run() {`

## `coregraphics`

### `crates/coregraphics/src/lib.rs` (47 functions)

- L91: `fn default() -> Self {`
- L129: `pub fn from_borrowed_framebuffer(fb: &mut Framebuffer) -> Self {`
- L146: `pub fn target_size(&self) -> (usize, usize) {`
- L161: `pub fn ctm(&self) -> CGAffineTransform {`
- L167: `pub fn blend_glyph_pixel(&mut self, x: i32, y: i32, cov: f32) {`
- L235: `fn fb_mut(&mut self) -> Option<&mut Framebuffer> {`
- L252: `pub fn set_current_cg_context(ctx: *mut CGContext) {`
- L257: `pub fn current_cg_context() -> *mut CGContext {`
- L263: `pub extern "C" fn cg_affine_transform_make_scale(sx: CGFloat, sy: CGFloat) -> CGAffineTransform {`
- L274: `pub extern "C" fn cg_affine_transform_make_translation(`
- L288: `pub extern "C" fn cg_affine_transform_concat(`
- L302: `pub extern "C" fn cg_affine_transform_is_identity(t: CGAffineTransform) -> bool {`
- L306: `pub extern "C" fn cg_affine_transform_invert(t: CGAffineTransform) -> CGAffineTransform {`
- L327: `fn cg_color_space_srgb_sym() -> usize {`
- L340: `pub extern "C" fn cg_color_space_create_device_rgb() -> CGColorSpaceRef {`
- L344: `pub extern "C" fn cg_color_space_create_with_name(_name: *const c_void) -> CGColorSpaceRef {`
- L348: `pub extern "C" fn cg_color_space_release(_cs: CGColorSpaceRef) {}`
- L350: `pub extern "C" fn cg_color_create_generic_rgb(`
- L361: `pub unsafe extern "C" fn cg_color_create(`
- L381: `pub extern "C" fn cg_color_release(color: *mut CGColorObj) {`
- L388: `pub extern "C" fn cg_context_set_fill_color_with_color(`
- L399: `pub extern "C" fn cg_context_noop_u32(_ctx: CGContextRef, _arg: u32) {}`
- L401: `pub extern "C" fn cg_bitmap_context_create(`
- L434: `pub extern "C" fn cg_context_release(ctx: CGContextRef) {`
- L441: `pub extern "C" fn cg_context_save_gstate(ctx: CGContextRef) {`
- L450: `pub extern "C" fn cg_context_restore_gstate(ctx: CGContextRef) {`
- L461: `pub extern "C" fn cg_context_set_rgb_fill_color(`
- L475: `pub extern "C" fn cg_context_set_rgb_stroke_color(`
- L489: `pub extern "C" fn cg_context_set_line_width(ctx: CGContextRef, width: CGFloat) {`
- L496: `pub extern "C" fn cg_context_translate_ctm(ctx: CGContextRef, tx: CGFloat, ty: CGFloat) {`
- L505: `pub extern "C" fn cg_context_scale_ctm(ctx: CGContextRef, sx: CGFloat, sy: CGFloat) {`
- L514: `pub extern "C" fn cg_context_fill_rect(ctx: CGContextRef, rect: CGRect) {`
- L533: `pub extern "C" fn cg_context_stroke_rect(ctx: CGContextRef, rect: CGRect) {`
- L552: `pub extern "C" fn cg_context_clear_rect(ctx: CGContextRef, rect: CGRect) {`
- L582: `pub extern "C" fn cg_main_display_id() -> CGDirectDisplayID {`
- L586: `pub extern "C" fn cg_display_pixels_wide(_display: CGDirectDisplayID) -> usize {`
- L590: `pub extern "C" fn cg_display_pixels_high(_display: CGDirectDisplayID) -> usize {`
- L594: `pub extern "C" fn cg_display_bounds(_display: CGDirectDisplayID) -> CGRect {`
- L604: `pub extern "C" fn cg_display_is_active(_display: CGDirectDisplayID) -> c_int {`
- L610: `pub fn resolve_coregraphics_symbol(symbol_name: &str) -> Option<usize> {`
- L705: `extern "C" fn cg_color_get_color_space(_color: *const c_void) -> *const c_void {`
- L709: `extern "C" fn cg_color_space_copy_name(_space: *const c_void) -> *const c_void {`
- L713: `extern "C" fn cg_event_noop_null() -> *const c_void {`
- L717: `extern "C" fn cg_event_noop_void() {}`
- L719: `extern "C" fn cg_event_zero_f64() -> f64 {`
- L723: `extern "C" fn cg_window_list_copy_info(_options: u32, _relative_to: u32) -> *const c_void {`
- L732: `fn cgcontext_fills_flipped_cocoa_rect() {`

### `crates/coregraphics/src/path_image.rs` (21 functions)

- L58: `pub extern "C" fn cg_path_create_mutable() -> *mut CGPath {`
- L62: `pub extern "C" fn cg_path_release(path: *mut CGPath) {`
- L69: `pub extern "C" fn cg_path_move_to_point(`
- L82: `pub extern "C" fn cg_path_add_line_to_point(`
- L95: `pub extern "C" fn cg_path_add_curve_to_point(`
- L114: `pub extern "C" fn cg_path_close_subpath(path: *mut CGPath) {`
- L120: `pub extern "C" fn cg_path_create_with_rect(`
- L137: `pub extern "C" fn cg_path_create_copy_by_transforming(`
- L162: `pub extern "C" fn cg_path_is_empty(path: *const CGPath) -> bool {`
- L169: `pub extern "C" fn cg_path_get_bounding_box(path: *const CGPath) -> CGRect {`
- L203: `pub extern "C" fn cg_path_apply(`
- L239: `fn apply_xform(t: *const CGAffineTransform, p: CGPoint) -> CGPoint {`
- L250: `pub extern "C" fn cg_rect_is_null(r: CGRect) -> bool {`
- L254: `pub extern "C" fn cg_rect_equal_to_rect(a: CGRect, b: CGRect) -> bool {`
- L258: `pub extern "C" fn cg_rect_contains_point(r: CGRect, p: CGPoint) -> bool {`
- L265: `pub extern "C" fn cg_rect_intersection(a: CGRect, b: CGRect) -> CGRect {`
- L282: `pub extern "C" fn cg_rect_apply_affine_transform(r: CGRect, t: CGAffineTransform) -> CGRect {`
- L328: `pub unsafe extern "C" fn cg_data_provider_create_with_data(`
- L342: `pub extern "C" fn cg_context_set_gray_fill_color(ctx: CGContextRef, gray: CGFloat, alpha: CGFloat) {`
- L346: `pub extern "C" fn cg_context_set_text_matrix(_ctx: CGContextRef, _t: CGAffineTransform) {}`
- L348: `pub extern "C" fn cg_context_draw_image(`

## `coretext`

### `crates/coretext/src/font_tables.rs` (53 functions)

- L25: `fn system_font_cache() -> &'static Arc<Vec<u8>> {`
- L47: `fn minimal_sfnt_font() -> Vec<u8> {`
- L77: `fn font_sfnt_map() -> &'static Mutex<HashMap<usize, Arc<Vec<u8>>>> {`
- L82: `fn descriptor_font_data() -> &'static Mutex<HashMap<usize, Arc<Vec<u8>>>> {`
- L87: `pub(crate) fn get_sfnt_bytes(font: *const c_void) -> Arc<Vec<u8>> {`
- L96: `pub(crate) fn glyph_id_for_char(font: *const c_void, ch: char) -> u16 {`
- L106: `pub(crate) fn glyph_advance(font: *const c_void, glyph: u16) -> CGFloat {`
- L118: `pub(crate) fn font_metrics_scaled(font: *const c_void) -> (CGFloat, CGFloat, CGFloat, u32) {`
- L132: `fn parse_sfnt_tables(data: &[u8]) -> Vec<(u32, &[u8])> {`
- L159: `pub fn copy_sfnt_table_cfdata(font: *const c_void, tag: u32) -> CFDataRef {`
- L169: `pub extern "C" fn ct_font_copy_available_tables(font: *const c_void, _options: u32) -> CFArrayRef {`
- L188: `pub extern "C" fn ct_font_copy_table(font: *const c_void, table: u32, _opts: u32) -> CFDataRef {`
- L192: `pub extern "C" fn ct_font_copy_graphics_font(`
- L202: `pub extern "C" fn ct_font_copy_font_descriptor(font: *const c_void) -> CFTypeRef {`
- L211: `pub extern "C" fn ct_font_copy_full_name(font: *const c_void) -> CFStringRef {`
- L215: `pub extern "C" fn ct_font_copy_localized_name(`
- L226: `pub extern "C" fn ct_font_copy_attribute(font: *const c_void, attr: CFStringRef) -> CFTypeRef {`
- L234: `pub extern "C" fn ct_font_copy_character_set(_font: *const c_void) -> CFTypeRef {`
- L238: `pub extern "C" fn ct_font_copy_variation(_font: *const c_void) -> CFDictionaryRef {`
- L242: `pub extern "C" fn ct_font_copy_variation_axes(_font: *const c_void) -> CFArrayRef {`
- L246: `pub extern "C" fn ct_font_create_copy_with_attributes(`
- L266: `pub extern "C" fn ct_font_create_copy_with_symbolic_traits(`
- L276: `pub extern "C" fn ct_font_create_for_string_with_language(`
- L293: `pub extern "C" fn ct_font_create_ui_font_for_language(`
- L309: `fn move_to(&mut self, x: f32, y: f32) {`
- L315: `fn line_to(&mut self, x: f32, y: f32) {`
- L321: `fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {`
- L341: `fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {`
- L356: `fn close(&mut self) {`
- L361: `pub extern "C" fn ct_font_create_path_for_glyph(`
- L382: `pub extern "C" fn ct_font_draw_glyphs(`
- L432: `pub extern "C" fn ct_font_get_bounding_box(font: *const c_void) -> CGRect {`
- L446: `pub extern "C" fn ct_font_get_bounding_rects_for_glyphs(`
- L513: `pub extern "C" fn ct_font_get_cap_height(font: *const c_void) -> CGFloat {`
- L517: `pub extern "C" fn ct_font_get_x_height(font: *const c_void) -> CGFloat {`
- L521: `pub extern "C" fn ct_font_get_slant_angle(_font: *const c_void) -> CGFloat {`
- L525: `pub extern "C" fn ct_font_get_symbolic_traits(_font: *const c_void) -> u32 {`
- L529: `pub extern "C" fn ct_font_get_underline_position(font: *const c_void) -> CGFloat {`
- L533: `pub extern "C" fn ct_font_get_underline_thickness(font: *const c_void) -> CGFloat {`
- L537: `pub extern "C" fn ct_font_get_glyph_count(font: *const c_void) -> CFIndex {`
- L548: `pub extern "C" fn ct_font_collection_create_from_available_fonts(`
- L554: `pub extern "C" fn ct_font_collection_create_matching_font_descriptors(`
- L561: `pub extern "C" fn ct_font_descriptor_copy_attribute(`
- L573: `pub extern "C" fn ct_font_descriptor_create_matching_font_descriptor(`
- L580: `pub extern "C" fn ct_font_descriptor_create_matching_font_descriptors(`
- L592: `pub extern "C" fn ct_font_manager_create_font_descriptor_from_data(data: CFDataRef) -> CFTypeRef {`
- L609: `pub fn attach_descriptor_sfnt_to_font(desc: CFTypeRef, font: *const c_void) {`
- L626: `pub extern "C" fn cg_image_source_create_with_data_provider(`
- L633: `pub extern "C" fn cg_image_source_create_image_at_index(`
- L683: `pub extern "C" fn lm_get_kbd_last() -> u8 {`
- L687: `pub extern "C" fn tis_copy_current_keyboard_input_source() -> CFTypeRef {`
- L691: `pub extern "C" fn tis_get_input_source_property(`
- L705: `pub fn ensure_cfdict_unused_import_satisfied() {`

### `crates/coretext/src/lib.rs` (27 functions)

- L52: `fn state() -> &'static Mutex<CtState> {`
- L88: `pub fn ensure_coretext_initialized() {`
- L99: `pub extern "C" fn ct_font_create_with_name(`
- L118: `pub extern "C" fn ct_font_create_with_font_descriptor(`
- L128: `pub(crate) fn register_font_handle() {}`
- L130: `pub extern "C" fn ct_font_descriptor_create_with_attributes(_attrs: CFDictionaryRef) -> CFTypeRef {`
- L134: `pub extern "C" fn ct_font_copy_family_name(font: *const c_void) -> CFStringRef {`
- L143: `pub extern "C" fn ct_font_get_size(font: *const c_void) -> CGFloat {`
- L151: `pub extern "C" fn ct_font_get_ascent(font: *const c_void) -> CGFloat {`
- L155: `pub extern "C" fn ct_font_get_descent(font: *const c_void) -> CGFloat {`
- L159: `pub extern "C" fn ct_font_get_leading(font: *const c_void) -> CGFloat {`
- L163: `pub extern "C" fn ct_font_get_units_per_em(font: *const c_void) -> u32 {`
- L169: `pub unsafe extern "C" fn ct_font_get_glyphs_for_characters(`
- L194: `pub unsafe extern "C" fn ct_font_get_advances_for_glyphs(`
- L225: `pub extern "C" fn ct_line_create_with_attributed_string(attr_str: CFTypeRef) -> *const c_void {`
- L238: `pub extern "C" fn ct_line_get_glyph_count(line: *const c_void) -> CFIndex {`
- L252: `pub unsafe extern "C" fn ct_line_get_typographic_bounds(`
- L279: `pub extern "C" fn ct_line_get_glyph_runs(_line: *const c_void) -> CFArrayRef {`
- L283: `pub extern "C" fn ct_line_get_bounds(_line: *const c_void, _opts: usize) -> CGRect {`
- L293: `pub extern "C" fn ct_font_manager_copy_available_font_family_names() -> CFArrayRef {`
- L298: `pub extern "C" fn ct_font_manager_register_fonts_for_url(`
- L306: `pub extern "C" fn cg_font_copy_table_for_tag(font: *const c_void, tag: u32) -> CFDataRef {`
- L310: `pub extern "C" fn cg_image_source_create_with_data(`
- L317: `pub extern "C" fn cg_image_source_copy_properties_at_index(`
- L328: `pub fn resolve_coretext_symbol(symbol_name: &str) -> Option<usize> {`
- L461: `fn ct_font_and_line_metrics_work() {`
- L480: `fn ct_font_create_for_string_with_language_does_not_deadlock() {`

## `darwin`

### `crates/darwin/src/crypto.rs` (10 functions)

- L32: `fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {`
- L84: `fn ctx_bit_len(ctx: &DarwinSha256Ctx) -> u64 {`
- L89: `fn set_ctx_bit_len(ctx: &mut DarwinSha256Ctx, bits: u64) {`
- L96: `pub unsafe extern "C" fn cc_sha256_init(ctx: *mut DarwinSha256Ctx) -> c_int {`
- L113: `pub unsafe extern "C" fn cc_sha256_update(`
- L158: `pub unsafe extern "C" fn cc_sha256_final(md: *mut u8, ctx: *mut DarwinSha256Ctx) -> c_int {`
- L190: `pub unsafe extern "C" fn cc_sha256(data: *const c_void, len: u32, md: *mut u8) -> *mut u8 {`
- L210: `pub fn sha256_bytes(bytes: &[u8]) -> [u8; CC_SHA256_DIGEST_LENGTH] {`
- L223: `pub unsafe extern "C" fn cc_hmac(`
- L301: `pub unsafe extern "C" fn cc_random_generate_bytes(bytes: *mut c_void, count: usize) -> c_int {`

### `crates/darwin/src/ctype.rs` (5 functions)

- L130: `pub extern "C" fn darwin_maskrune(c: i32, f: c_ulong) -> c_int {`
- L138: `pub extern "C" fn darwin_maskrune_l(c: i32, f: c_ulong, _loc: *const c_void) -> c_int {`
- L142: `pub extern "C" fn darwin_tolower(c: i32) -> i32 {`
- L150: `pub extern "C" fn darwin_toupper(c: i32) -> i32 {`
- L158: `pub extern "C" fn darwin_mb_cur_max_l(_loc: *const c_void) -> c_int {`

### `crates/darwin/src/dispatch.rs` (42 functions)

- L23: `fn block_refcounts() -> &'static Mutex<HashMap<usize, usize>> {`
- L28: `fn byref_refcounts() -> &'static Mutex<HashMap<usize, usize>> {`
- L35: `pub fn set_objc_rc_hooks(`
- L110: `pub unsafe extern "C" fn darwin_block_copy(block_ptr: *const c_void) -> *mut c_void {`
- L166: `pub unsafe extern "C" fn darwin_block_release(block_ptr: *mut c_void) {`
- L209: `pub unsafe extern "C" fn darwin_block_object_assign(`
- L304: `pub unsafe extern "C" fn darwin_block_object_dispose(obj: *const c_void, flags: c_int) {`
- L370: `fn main_queue_backlog() -> &'static Mutex<VecDeque<usize>> {`
- L375: `fn global_queue_singleton() -> *mut DispatchQueue {`
- L388: `pub fn drain_main_dispatch_queue() -> usize {`
- L404: `fn invoke_and_release_block(blk_ptr: *mut c_void) {`
- L420: `pub unsafe extern "C" fn darwin_dispatch_queue_create(`
- L439: `pub extern "C" fn darwin_dispatch_get_global_queue(`
- L450: `pub unsafe extern "C" fn darwin_dispatch_async(queue: *mut DispatchQueue, block: *const c_void) {`
- L478: `pub unsafe extern "C" fn darwin_dispatch_sync(_queue: *mut DispatchQueue, block: *const c_void) {`
- L494: `pub unsafe extern "C" fn darwin_dispatch_once_f(`
- L527: `pub unsafe extern "C" fn darwin_dispatch_once(predicate: *mut AtomicI64, block: *const c_void) {`
- L561: `pub extern "C" fn darwin_dispatch_semaphore_create(value: c_long) -> *mut DispatchSemaphore {`
- L573: `pub unsafe extern "C" fn darwin_dispatch_semaphore_signal(sem: *mut DispatchSemaphore) -> c_long {`
- L590: `pub unsafe extern "C" fn darwin_dispatch_semaphore_wait(`
- L651: `pub extern "C" fn darwin_dispatch_group_create() -> *mut DispatchGroup {`
- L660: `pub unsafe extern "C" fn darwin_dispatch_group_enter(group: *mut DispatchGroup) {`
- L673: `pub unsafe extern "C" fn darwin_dispatch_group_leave(group: *mut DispatchGroup) {`
- L689: `pub unsafe extern "C" fn darwin_dispatch_group_wait(`
- L710: `pub extern "C" fn darwin_dispatch_retain(_obj: *mut c_void) {}`
- L711: `pub extern "C" fn darwin_dispatch_release(_obj: *mut c_void) {}`
- L712: `pub extern "C" fn darwin_dispatch_resume(_obj: *mut c_void) {}`
- L713: `pub extern "C" fn darwin_dispatch_assert_queue(_q: *mut c_void) {}`
- L714: `pub extern "C" fn darwin_dispatch_queue_set_width(_q: *mut c_void, _width: c_long) {}`
- L716: `fn monotonic_nanos() -> u64 {`
- L727: `pub extern "C" fn darwin_dispatch_time(when: u64, delta: i64) -> u64 {`
- L735: `pub extern "C" fn darwin_dispatch_queue_attr_make_with_qos_class(`
- L745: `pub unsafe extern "C" fn darwin_dispatch_async_f(`
- L763: `pub unsafe extern "C" fn darwin_dispatch_after(`
- L774: `pub unsafe extern "C" fn darwin_dispatch_after_f(`
- L786: `pub unsafe extern "C" fn darwin_dispatch_group_notify(`
- L797: `pub unsafe extern "C" fn darwin_dispatch_data_create(`
- L812: `pub extern "C" fn darwin_dispatch_data_get_size(data: *const c_void) -> usize {`
- L821: `pub fn resolve_dispatch_symbol(symbol_name: &str) -> Option<usize> {`
- L877: `extern "C" fn darwin_dispatch_walltime(when: *const libc::timespec, delta: i64) -> u64 {`
- L894: `extern "C" fn darwin_dispatch_queue_get_label(_queue: *const c_void) -> *const libc::c_char {`
- L898: `extern "C" fn darwin_dispatch_source_set_timer(`

### `crates/darwin/src/dyld.rs` (19 functions)

- L31: `fn dyld_state() -> &'static Mutex<DyldState> {`
- L43: `pub fn set_guest_process_args(argc: c_int, argv: *mut *mut c_char) {`
- L55: `pub fn clear_guest_dyld_images() {`
- L64: `pub fn register_guest_dyld_image(`
- L104: `pub extern "C" fn darwin_dyld_image_count() -> u32 {`
- L111: `pub extern "C" fn darwin_dyld_get_image_header(image_index: u32) -> *const c_void {`
- L123: `pub extern "C" fn darwin_dyld_get_image_vmaddr_slide(image_index: u32) -> isize {`
- L131: `pub extern "C" fn darwin_dyld_get_image_name(image_index: u32) -> *const c_char {`
- L145: `pub unsafe extern "C" fn darwin_dyld_register_func_for_add_image(func: *const c_void) {`
- L168: `pub unsafe extern "C" fn darwin_dyld_register_func_for_remove_image(func: *const c_void) {`
- L179: `pub extern "C" fn darwin_ns_get_mach_execute_header() -> *const c_void {`
- L193: `pub extern "C" fn darwin_ns_get_argc() -> *mut c_int {`
- L197: `pub extern "C" fn darwin_ns_get_argv() -> *mut *mut *mut c_char {`
- L201: `pub extern "C" fn darwin_ns_get_environ() -> *mut *mut *mut c_char {`
- L216: `pub unsafe extern "C" fn darwin_dladdr(addr: *const c_void, info: *mut libc::Dl_info) -> c_int {`
- L245: `pub unsafe extern "C" fn darwin_getsectiondata(`
- L314: `fn guest_global_exports() -> &'static Mutex<std::collections::HashMap<String, usize>> {`
- L320: `pub fn register_guest_global_symbol(name: &str, addr: usize) {`
- L332: `pub fn lookup_guest_global_symbol(name: &str) -> Option<usize> {`

### `crates/darwin/src/errno.rs` (5 functions)

- L42: `pub fn linux_errno_to_darwin(linux_err: c_int) -> c_int {`
- L79: `pub fn darwin_errno_to_linux(darwin_err: c_int) -> c_int {`
- L115: `pub fn sync_darwin_errno_from_host() -> c_int {`
- L125: `pub fn set_darwin_errno(darwin_err: c_int) {`
- L130: `pub extern "C" fn darwin_error_ptr() -> *mut c_int {`

### `crates/darwin/src/fs.rs` (43 functions)

- L74: `fn linux_stat_to_darwin(st: &libc::stat) -> DarwinStat {`
- L111: `pub fn darwin_open_flags_to_linux(darwin_flags: c_int) -> c_int {`
- L136: `pub fn linux_open_flags_to_darwin(linux_flags: c_int) -> c_int {`
- L161: `pub unsafe extern "C" fn darwin_write(fd: c_int, buf: *const c_void, count: usize) -> isize {`
- L172: `pub unsafe extern "C" fn darwin_read(fd: c_int, buf: *mut c_void, count: usize) -> isize {`
- L185: `pub unsafe extern "C" fn darwin_readv(fd: c_int, iov: *const libc::iovec, iovcnt: c_int) -> isize {`
- L197: `pub unsafe extern "C" fn darwin_writev(fd: c_int, iov: *const libc::iovec, iovcnt: c_int) -> isize {`
- L225: `fn virtual_file_bytes(path: *const c_char) -> Option<&'static [u8]> {`
- L239: `fn open_virtual_memfd(bytes: &[u8]) -> c_int {`
- L263: `pub unsafe extern "C" fn darwin_fopen(path: *const c_char, mode: *const c_char) -> *mut libc::FILE {`
- L283: `pub unsafe extern "C" fn darwin_open(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {`
- L310: `pub extern "C" fn darwin_close(fd: c_int) -> c_int {`
- L319: `pub extern "C" fn darwin_lseek(fd: c_int, offset: i64, whence: c_int) -> i64 {`
- L328: `pub extern "C" fn darwin_isatty(fd: c_int) -> c_int {`
- L333: `pub extern "C" fn darwin_dup(oldfd: c_int) -> c_int {`
- L342: `pub extern "C" fn darwin_dup2(oldfd: c_int, newfd: c_int) -> c_int {`
- L353: `pub unsafe extern "C" fn darwin_pipe(fds: *mut c_int) -> c_int {`
- L362: `pub extern "C" fn darwin_fcntl(fd: c_int, cmd: c_int, arg: usize) -> c_int {`
- L440: `pub unsafe extern "C" fn darwin_stat(path: *const c_char, buf: *mut DarwinStat) -> c_int {`
- L469: `pub unsafe extern "C" fn darwin_lstat(path: *const c_char, buf: *mut DarwinStat) -> c_int {`
- L488: `pub unsafe extern "C" fn darwin_fstat(fd: c_int, buf: *mut DarwinStat) -> c_int {`
- L507: `pub unsafe extern "C" fn darwin_mkdir(path: *const c_char, mode: u16) -> c_int {`
- L518: `pub unsafe extern "C" fn darwin_rmdir(path: *const c_char) -> c_int {`
- L529: `pub unsafe extern "C" fn darwin_unlink(path: *const c_char) -> c_int {`
- L540: `pub unsafe extern "C" fn darwin_rename(old: *const c_char, new: *const c_char) -> c_int {`
- L551: `pub unsafe extern "C" fn darwin_access(path: *const c_char, mode: c_int) -> c_int {`
- L569: `pub unsafe extern "C" fn darwin_getcwd(buf: *mut c_char, size: usize) -> *mut c_char {`
- L580: `pub unsafe extern "C" fn darwin_chdir(path: *const c_char) -> c_int {`
- L593: `pub unsafe extern "C" fn darwin_mmap(`
- L615: `pub unsafe extern "C" fn darwin_munmap(addr: *mut c_void, len: usize) -> c_int {`
- L626: `pub unsafe extern "C" fn darwin_mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int {`
- L637: `pub unsafe extern "C" fn darwin_madvise(addr: *mut c_void, len: usize, advice: c_int) -> c_int {`
- L658: `fn dir_cache() -> &'static std::sync::Mutex<std::collections::HashMap<usize, Box<DarwinDirent>>> {`
- L665: `fn translate_dirent(host: &libc::dirent, out: &mut DarwinDirent) {`
- L683: `pub unsafe extern "C" fn darwin_readdir(dirp: *mut libc::DIR) -> *mut DarwinDirent {`
- L710: `pub unsafe extern "C" fn darwin_readdir_r(`
- L732: `pub unsafe extern "C" fn darwin_closedir(dirp: *mut libc::DIR) -> c_int {`
- L742: `pub unsafe extern "C" fn darwin_fdopendir(fd: c_int) -> *mut libc::DIR {`
- L752: `pub unsafe extern "C" fn darwin_openat(`
- L776: `pub extern "C" fn darwin_copyfile_state_alloc() -> *mut c_void {`
- L782: `pub unsafe extern "C" fn darwin_copyfile_state_free(state: *mut c_void) -> c_int {`
- L791: `pub unsafe extern "C" fn darwin_copyfile_state_get(`
- L801: `pub unsafe extern "C" fn darwin_copyfile(`

### `crates/darwin/src/fsevents.rs` (9 functions)

- L11: `pub extern "C" fn fs_event_stream_create(`
- L28: `pub extern "C" fn fs_event_stream_set_dispatch_queue(_stream: *mut FSEventStream, _q: *mut c_void) {`
- L33: `pub unsafe extern "C" fn fs_event_stream_start(stream: *mut FSEventStream) -> u8 {`
- L43: `pub unsafe extern "C" fn fs_event_stream_stop(stream: *mut FSEventStream) {`
- L49: `pub extern "C" fn fs_event_stream_flush_sync(_stream: *mut FSEventStream) {}`
- L50: `pub extern "C" fn fs_event_stream_invalidate(_stream: *mut FSEventStream) {}`
- L54: `pub unsafe extern "C" fn fs_event_stream_release(stream: *mut FSEventStream) {`
- L68: `pub unsafe extern "C" fn uc_key_translate(`
- L88: `pub fn resolve_fsevents_symbol(normalized: &str) -> Option<usize> {`

### `crates/darwin/src/hotkey.rs` (12 functions)

- L48: `fn registry() -> &'static Mutex<Registry> {`
- L61: `pub fn carbon_modifiers(ns_flags: u64) -> u32 {`
- L79: `pub extern "C" fn RegisterEventHotKey(`
- L118: `pub extern "C" fn UnregisterEventHotKey(hot_ref: *mut c_void) -> i32 {`
- L132: `pub extern "C" fn InstallEventHandler(`
- L165: `pub extern "C" fn RemoveEventHandler(handler_ref: *mut c_void) -> i32 {`
- L177: `pub extern "C" fn GetEventDispatcherTarget() -> *mut c_void {`
- L183: `pub extern "C" fn GetApplicationEventTarget() -> *mut c_void {`
- L188: `pub extern "C" fn GetEventParameter(`
- L216: `pub fn dispatch_key(key_code: i32, carbon_mods: u32) {`
- L259: `extern "C" fn on_hotkey(_next: *mut c_void, event: *mut c_void, _user: *mut c_void) -> i32 {`
- L278: `fn register_dispatch_and_unregister_hotkey() {`

### `crates/darwin/src/lib.rs` (34 functions)

- L40: `pub extern "C" fn darwin_exit(status: c_int) -> ! {`
- L49: `pub extern "C" fn darwin_underscore_exit(status: c_int) -> ! {`
- L55: `pub extern "C" fn darwin_atexit(_func: *const c_void) -> c_int {`
- L60: `pub extern "C" fn darwin_cxa_atexit(`
- L73: `pub extern "C" fn darwin_stack_chk_fail() -> ! {`
- L83: `pub unsafe extern "C" fn darwin_puts(s: *const c_char) -> c_int {`
- L95: `pub unsafe extern "C" fn darwin_getenv(name: *const c_char) -> *mut c_char {`
- L103: `pub extern "C" fn darwin_getpid() -> c_int {`
- L108: `pub extern "C" fn darwin_getuid() -> c_uint {`
- L113: `pub extern "C" fn darwin_geteuid() -> c_uint {`
- L118: `pub extern "C" fn darwin_usleep(usec: c_uint) -> c_int {`
- L123: `pub extern "C" fn darwin_sleep(seconds: c_uint) -> c_uint {`
- L132: `pub unsafe extern "C" fn darwin_clock_gettime(clk_id: c_int, tp: *mut libc::timespec) -> c_int {`
- L154: `pub extern "C" fn darwin_dyld_stub_binder() -> ! {`
- L163: `pub fn resolve_libsystem_symbol(symbol_name: &str) -> Option<usize> {`
- L469: `fn host_stdio_ptr(sym: &'static [u8]) -> Option<usize> {`
- L480: `fn host_setjmp_addr() -> Option<usize> {`
- L484: `fn host_longjmp_addr() -> Option<usize> {`
- L490: `pub unsafe extern "C" fn darwin_memset_pattern16(`
- L515: `fn copy_cstr_field(dst: &mut [c_char; 256], val: &[u8]) {`
- L525: `pub unsafe extern "C" fn darwin_getentropy(buf: *mut c_void, len: usize) -> c_int {`
- L552: `pub extern "C" fn darwin_getpagesize() -> c_int {`
- L556: `pub extern "C" fn darwin_arc4random_uniform(upper_bound: u32) -> u32 {`
- L566: `pub extern "C" fn darwin_fpclassifyd(x: f64) -> c_int {`
- L577: `pub extern "C" fn darwin_pthread_main_np() -> c_int {`
- L590: `pub unsafe extern "C" fn darwin_getxattr(`
- L607: `pub unsafe extern "C" fn darwin_removexattr(`
- L619: `pub extern "C" fn darwin_statfs(_path: *const libc::c_char, buf: *mut c_void) -> c_int {`
- L630: `pub extern "C" fn darwin_os_object_release(_obj: *mut c_void) -> *mut c_void {`
- L636: `pub unsafe extern "C" fn darwin_uname(name: *mut DarwinUtsname) -> c_int {`
- L655: `fn resolves_core_libsystem_symbols() {`
- L670: `fn common_crypto_sha256_and_ctype_match_spec() {`
- L692: `fn translates_darwin_open_flags_and_errno() {`
- L699: `fn darwin_static_mutex_and_unfair_lock_work() {`

### `crates/darwin/src/math.rs` (120 functions)

- L25: `pub extern "C" fn darwin_sincosf_stret(x: f32) -> SincosStretF {`
- L33: `pub extern "C" fn darwin_sincos_stret(x: f64) -> SincosStretD {`
- L49: `pub unsafe extern "C" fn darwin_chkstk() {`
- L74: `pub unsafe extern "C" fn darwin_chkstk() {}`
- L78: `pub unsafe extern "C" fn darwin_bzero(s: *mut c_void, n: usize) {`
- L87: `pub unsafe extern "C" fn darwin_memcpy_chk(`
- L100: `pub unsafe extern "C" fn darwin_memmove_chk(`
- L116: `pub unsafe extern "C" fn darwin_memset_chk(`
- L129: `pub unsafe extern "C" fn darwin_strcpy_chk(`
- L146: `pub unsafe extern "C" fn darwin_strncpy_chk(`
- L160: `pub extern "C" fn darwin_udivti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> u128 {`
- L166: `pub extern "C" fn darwin_umodti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> u128 {`
- L174: `pub unsafe extern "C" fn darwin_assert_rtn(`
- L211: `pub unsafe extern "C" fn darwin_os_log_impl(`
- L226: `pub unsafe extern "C" fn darwin_os_signpost_emit() {}`
- L232: `pub unsafe extern "C" fn darwin_cxa_guard_acquire(guard: *mut AtomicU64) -> c_int {`
- L255: `pub unsafe extern "C" fn darwin_cxa_guard_release(guard: *mut AtomicU64) {`
- L263: `pub unsafe extern "C" fn darwin_cxa_guard_abort(guard: *mut AtomicU64) {`
- L271: `pub unsafe extern "C" fn darwin_cxx_new(size: usize) -> *mut c_void {`
- L280: `pub unsafe extern "C" fn darwin_cxx_delete(ptr_val: *mut c_void) {`
- L287: `pub unsafe extern "C" fn darwin_cxx_mutex_lock(mu: *mut DarwinPthreadMutex) {`
- L302: `pub unsafe extern "C" fn darwin_cxx_mutex_unlock(mu: *mut DarwinPthreadMutex) {`
- L311: `pub unsafe extern "C" fn darwin_cxx_mutex_destroy(mu: *mut DarwinPthreadMutex) {`
- L318: `pub extern "C" fn darwin_clock_gettime_nsec_np(clk_id: c_int) -> u64 {`
- L333: `pub extern "C" fn darwin_tlv_atexit(_dtor: *const c_void, _obj: *mut c_void) {}`
- L335: `pub extern "C" fn darwin_availability_version_check(_count: u32, _versions: *const c_void) -> bool {`
- L339: `pub extern "C" fn darwin_sin(x: f64) -> f64 {`
- L342: `pub extern "C" fn darwin_sinf(x: f32) -> f32 {`
- L345: `pub extern "C" fn darwin_sinh(x: f64) -> f64 {`
- L348: `pub extern "C" fn darwin_cos(x: f64) -> f64 {`
- L351: `pub extern "C" fn darwin_cosf(x: f32) -> f32 {`
- L354: `pub extern "C" fn darwin_cosh(x: f64) -> f64 {`
- L357: `pub extern "C" fn darwin_tan(x: f64) -> f64 {`
- L360: `pub extern "C" fn darwin_tanf(x: f32) -> f32 {`
- L363: `pub extern "C" fn darwin_tanh(x: f64) -> f64 {`
- L366: `pub extern "C" fn darwin_asin(x: f64) -> f64 {`
- L369: `pub extern "C" fn darwin_asinf(x: f32) -> f32 {`
- L372: `pub extern "C" fn darwin_asinh(x: f64) -> f64 {`
- L375: `pub extern "C" fn darwin_acos(x: f64) -> f64 {`
- L378: `pub extern "C" fn darwin_acosf(x: f32) -> f32 {`
- L381: `pub extern "C" fn darwin_acosh(x: f64) -> f64 {`
- L384: `pub extern "C" fn darwin_atan(x: f64) -> f64 {`
- L387: `pub extern "C" fn darwin_atanf(x: f32) -> f32 {`
- L390: `pub extern "C" fn darwin_atanh(x: f64) -> f64 {`
- L393: `pub extern "C" fn darwin_atan2(y: f64, x: f64) -> f64 {`
- L396: `pub extern "C" fn darwin_atan2f(y: f32, x: f32) -> f32 {`
- L399: `pub extern "C" fn darwin_exp(x: f64) -> f64 {`
- L402: `pub extern "C" fn darwin_expf(x: f32) -> f32 {`
- L405: `pub extern "C" fn darwin_exp2(x: f64) -> f64 {`
- L408: `pub extern "C" fn darwin_exp2f(x: f32) -> f32 {`
- L411: `pub extern "C" fn darwin_log(x: f64) -> f64 {`
- L414: `pub extern "C" fn darwin_logf(x: f32) -> f32 {`
- L417: `pub extern "C" fn darwin_log2(x: f64) -> f64 {`
- L420: `pub extern "C" fn darwin_log2f(x: f32) -> f32 {`
- L423: `pub extern "C" fn darwin_log10(x: f64) -> f64 {`
- L426: `pub extern "C" fn darwin_log10f(x: f32) -> f32 {`
- L429: `pub extern "C" fn darwin_pow(x: f64, y: f64) -> f64 {`
- L432: `pub extern "C" fn darwin_powf(x: f32, y: f32) -> f32 {`
- L435: `pub extern "C" fn darwin_cbrt(x: f64) -> f64 {`
- L438: `pub extern "C" fn darwin_cbrtf(x: f32) -> f32 {`
- L441: `pub extern "C" fn darwin_sqrt(x: f64) -> f64 {`
- L444: `pub extern "C" fn darwin_sqrtf(x: f32) -> f32 {`
- L447: `pub extern "C" fn darwin_ceil(x: f64) -> f64 {`
- L450: `pub extern "C" fn darwin_ceilf(x: f32) -> f32 {`
- L453: `pub extern "C" fn darwin_floor(x: f64) -> f64 {`
- L456: `pub extern "C" fn darwin_floorf(x: f32) -> f32 {`
- L459: `pub extern "C" fn darwin_round(x: f64) -> f64 {`
- L462: `pub extern "C" fn darwin_roundf(x: f32) -> f32 {`
- L465: `pub extern "C" fn darwin_trunc(x: f64) -> f64 {`
- L468: `pub extern "C" fn darwin_truncf(x: f32) -> f32 {`
- L471: `pub extern "C" fn darwin_fmod(x: f64, y: f64) -> f64 {`
- L474: `pub extern "C" fn darwin_fmodf(x: f32, y: f32) -> f32 {`
- L477: `pub extern "C" fn darwin_hypot(x: f64, y: f64) -> f64 {`
- L480: `pub extern "C" fn darwin_hypotf(x: f32, y: f32) -> f32 {`
- L483: `pub extern "C" fn darwin_copysign(x: f64, y: f64) -> f64 {`
- L486: `pub extern "C" fn darwin_copysignf(x: f32, y: f32) -> f32 {`
- L489: `pub extern "C" fn darwin_fma(x: f64, y: f64, z: f64) -> f64 {`
- L492: `pub extern "C" fn darwin_fmaf(x: f32, y: f32, z: f32) -> f32 {`
- L496: `fn host_rtld_sym(name: &str) -> Option<usize> {`
- L509: `pub fn resolve_math_and_runtime_symbol(normalized: &str) -> Option<usize> {`
- L687: `pub unsafe extern "C" fn darwin_strerror_r(`
- L720: `pub fn set_guest_dl_hooks(dlopen: GuestDlopenFn, dlsym: GuestDlsymFn) {`
- L735: `pub unsafe extern "C" fn darwin_dlopen(path: *const std::ffi::c_char, mode: c_int) -> *mut c_void {`
- L764: `pub unsafe extern "C" fn darwin_dlsym(`
- L804: `pub extern "C" fn darwin_divti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> i128 {`
- L810: `pub extern "C" fn darwin_modti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> i128 {`
- L816: `pub extern "C" fn darwin_truncsfhf2(val: f32) -> u16 {`
- L834: `pub extern "C" fn darwin_dyld_is_objc_constant(_addr: *const c_void) -> bool {`
- L838: `pub extern "C" fn darwin_os_system_version_get_current_version(_ver: *mut c_void) -> u8 {`
- L842: `pub extern "C" fn darwin_os_signpost_id_generate(_log: *const c_void) -> u64 {`
- L846: `pub extern "C" fn darwin_csops(_pid: c_int, _ops: u32, _buf: *mut c_void, _sz: usize) -> c_int {`
- L852: `pub unsafe extern "C" fn darwin_arc4random_buf(buf: *mut c_void, nbytes: usize) {`
- L857: `pub extern "C" fn darwin_pthread_get_stackaddr_np(t: libc::pthread_t) -> *mut c_void {`
- L878: `pub extern "C" fn darwin_pthread_get_stacksize_np(t: libc::pthread_t) -> usize {`
- L899: `pub extern "C" fn darwin_hardware_concurrency() -> c_uint {`
- L905: `pub extern "C" fn darwin_next_prime(n: usize) -> usize {`
- L918: `pub extern "C" fn darwin_gxx_personality_v0(`
- L928: `pub extern "C" fn darwin_malloc_good_size(size: usize) -> usize {`
- L932: `pub extern "C" fn darwin_malloc_default_zone() -> *const c_void {`
- L936: `pub extern "C" fn darwin_issetugid() -> c_int {`
- L940: `pub extern "C" fn darwin_os_log_create(`
- L947: `pub extern "C" fn darwin_os_signpost_enabled(_log: *const c_void) -> bool {`
- L957: `pub unsafe extern "C" fn darwin_snprintf_l() {`
- L968: `pub unsafe extern "C" fn darwin_snprintf_l() {}`
- L976: `pub unsafe extern "C" fn darwin_sscanf_l() {`
- L988: `pub unsafe extern "C" fn darwin_sscanf_l() {}`
- L990: `fn c_locale() -> libc::locale_t {`
- L998: `fn resolve_locale(loc: libc::locale_t) -> libc::locale_t {`
- L1008: `pub unsafe extern "C" fn darwin_strtod_l(`
- L1018: `pub unsafe extern "C" fn darwin_strtof_l(`
- L1028: `pub unsafe extern "C" fn darwin_strtoll_l(`
- L1039: `pub unsafe extern "C" fn darwin_strtoull_l(`
- L1050: `pub unsafe extern "C" fn darwin_freelocale(loc: libc::locale_t) {`
- L1057: `fn asprintf(strp: *mut *mut c_char, fmt: *const c_char, ...) -> c_int;`
- L1058: `fn strtod_l(nptr: *const c_char, endptr: *mut *mut c_char, loc: libc::locale_t) -> f64;`
- L1059: `fn strtof_l(nptr: *const c_char, endptr: *mut *mut c_char, loc: libc::locale_t) -> f32;`
- L1060: `fn strtoll_l(`
- L1066: `fn strtoull_l(`
- L1080: `pub unsafe extern "C" fn darwin_asprintf_l() {`
- L1092: `pub unsafe extern "C" fn darwin_asprintf_l() {}`

### `crates/darwin/src/sync.rs` (38 functions)

- L61: `pub unsafe extern "C" fn darwin_os_unfair_lock_lock(lock: *mut AtomicU32) {`
- L90: `pub unsafe extern "C" fn darwin_os_unfair_lock_trylock(lock: *mut AtomicU32) -> bool {`
- L104: `pub unsafe extern "C" fn darwin_os_unfair_lock_unlock(lock: *mut AtomicU32) {`
- L129: `pub unsafe extern "C" fn darwin_os_unfair_lock_assert_owner(lock: *const AtomicU32) {`
- L143: `unsafe fn ensure_linux_mutex(m: *mut DarwinPthreadMutex) -> *mut libc::pthread_mutex_t {`
- L163: `pub unsafe extern "C" fn darwin_pthread_mutexattr_init(attr: *mut DarwinPthreadMutexAttr) -> c_int {`
- L176: `pub unsafe extern "C" fn darwin_pthread_mutexattr_destroy(`
- L188: `pub unsafe extern "C" fn darwin_pthread_mutexattr_settype(`
- L208: `pub unsafe extern "C" fn darwin_pthread_mutex_init(`
- L230: `pub unsafe extern "C" fn darwin_pthread_mutex_destroy(mutex: *mut DarwinPthreadMutex) -> c_int {`
- L246: `pub unsafe extern "C" fn darwin_pthread_mutex_lock(mutex: *mut DarwinPthreadMutex) -> c_int {`
- L256: `pub unsafe extern "C" fn darwin_pthread_mutex_trylock(mutex: *mut DarwinPthreadMutex) -> c_int {`
- L266: `pub unsafe extern "C" fn darwin_pthread_mutex_unlock(mutex: *mut DarwinPthreadMutex) -> c_int {`
- L276: `unsafe fn ensure_linux_cond(c: *mut DarwinPthreadCond) -> *mut libc::pthread_cond_t {`
- L314: `pub unsafe extern "C" fn darwin_pthread_cond_init(`
- L344: `pub unsafe extern "C" fn darwin_pthread_cond_destroy(cond: *mut DarwinPthreadCond) -> c_int {`
- L365: `pub unsafe extern "C" fn darwin_pthread_cond_wait(`
- L378: `pub unsafe extern "C" fn darwin_pthread_cond_timedwait(`
- L394: `pub unsafe extern "C" fn darwin_pthread_cond_signal(cond: *mut DarwinPthreadCond) -> c_int {`
- L404: `pub unsafe extern "C" fn darwin_pthread_cond_broadcast(cond: *mut DarwinPthreadCond) -> c_int {`
- L414: `unsafe fn ensure_linux_rwlock(rw: *mut DarwinPthreadRwlock) -> *mut libc::pthread_rwlock_t {`
- L434: `pub unsafe extern "C" fn darwin_pthread_rwlock_init(`
- L450: `pub unsafe extern "C" fn darwin_pthread_rwlock_rdlock(rw: *mut DarwinPthreadRwlock) -> c_int {`
- L460: `pub unsafe extern "C" fn darwin_pthread_rwlock_wrlock(rw: *mut DarwinPthreadRwlock) -> c_int {`
- L470: `pub unsafe extern "C" fn darwin_pthread_rwlock_unlock(rw: *mut DarwinPthreadRwlock) -> c_int {`
- L480: `pub unsafe extern "C" fn darwin_pthread_rwlock_destroy(rw: *mut DarwinPthreadRwlock) -> c_int {`
- L498: `pub unsafe extern "C" fn darwin_pthread_once(`
- L548: `pub unsafe extern "C" fn darwin_pthread_attr_init(attr: *mut DarwinPthreadAttr) -> c_int {`
- L560: `pub unsafe extern "C" fn darwin_pthread_attr_destroy(attr: *mut DarwinPthreadAttr) -> c_int {`
- L569: `pub unsafe extern "C" fn darwin_pthread_attr_setdetachstate(`
- L587: `pub unsafe extern "C" fn darwin_pthread_attr_setstacksize(`
- L602: `pub unsafe extern "C" fn darwin_pthread_create(`
- L620: `pub unsafe extern "C" fn darwin_pthread_condattr_init(attr: *mut DarwinPthreadCondAttr) -> c_int {`
- L632: `pub unsafe extern "C" fn darwin_pthread_condattr_destroy(`
- L643: `pub unsafe extern "C" fn darwin_pthread_cond_timedwait_relative_np(`
- L672: `pub unsafe extern "C" fn darwin_pthread_setname_np(name: *const std::ffi::c_char) -> c_int {`
- L687: `pub unsafe extern "C" fn darwin_pthread_getname_np(`
- L695: `pub extern "C" fn darwin_pthread_set_qos_class_self_np(_qos: c_int, _rel_prio: c_int) -> c_int {`

### `crates/darwin/src/sys.rs` (8 functions)

- L12: `pub fn set_guest_executable_path(path: impl Into<String>) {`
- L21: `pub fn guest_executable_path() -> Option<String> {`
- L32: `pub unsafe extern "C" fn darwin_ns_get_executable_path(`
- L70: `pub unsafe extern "C" fn darwin_sysctlbyname(`
- L167: `pub unsafe extern "C" fn darwin_sysctl(`
- L256: `fn write_sysctl_u32(val: u32, oldp: *mut c_void, oldlenp: *mut usize) -> c_int {`
- L260: `fn write_sysctl_u64(val: u64, oldp: *mut c_void, oldlenp: *mut usize) -> c_int {`
- L264: `fn write_sysctl_bytes(data: &[u8], oldp: *mut c_void, oldlenp: *mut usize) -> c_int {`

### `crates/darwin/src/tlv.rs` (5 functions)

- L25: `fn templates() -> &'static Mutex<HashMap<usize, TlvTemplate>> {`
- L36: `pub fn register_tlv_template(init_data: Vec<u8>, total_size: usize) -> usize {`
- L58: `pub unsafe extern "C" fn unloved_tlv_get_addr_inner(desc: *const TlvDescriptor) -> *mut c_void {`
- L151: `pub fn darwin_tlv_get_addr(desc: *const TlvDescriptor) -> *mut c_void;`
- L155: `pub unsafe extern "C" fn darwin_tlv_get_addr(desc: *const TlvDescriptor) -> *mut c_void {`

## `diagnostics`

### `crates/diagnostics/src/lib.rs` (6 functions)

- L11: `pub fn init_logging(verbose: bool) {`
- L36: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- L77: `pub fn new(target: impl Into<String>) -> Self {`
- L87: `pub fn push(`
- L102: `pub fn has_errors(&self) -> bool {`
- L114: `fn report_tracks_errors() {`

## `dmg`

### `crates/dmg/src/cache.rs` (5 functions)

- L16: `pub fn cache_root() -> PathBuf {`
- L34: `pub fn fingerprint_dmg(path: &Path) -> Result<String, DmgError> {`
- L78: `pub fn lookup_cached_app(entry_dir: &Path, app_name: &str) -> Option<PathBuf> {`
- L89: `pub fn write_complete_marker(entry_dir: &Path, app_name: &str) -> Result<(), DmgError> {`
- L96: `pub fn read_complete_marker(entry_dir: &Path) -> Option<String> {`

### `crates/dmg/src/hfsplus.rs` (19 functions)

- L88: `pub fn open(mut image: DiskImage) -> Result<Self, DmgError> {`
- L152: `pub fn list_app_bundles(&self) -> Vec<String> {`
- L168: `pub fn extract_app_bundle(`
- L248: `fn load_extents_overflow(&mut self) -> Result<(), DmgError> {`
- L301: `fn load_catalog(&mut self) -> Result<(), DmgError> {`
- L388: `fn read_btree_header(`
- L415: `fn collect_extents(&self, file_id: u32, fork: &ForkData) -> Vec<Extent> {`
- L446: `fn read_fork_range(`
- L487: `fn read_fork_to_vec(&mut self, file_id: u32, fork: &ForkData) -> Result<Vec<u8>, DmgError> {`
- L497: `fn extract_fork_to_file(`
- L533: `fn parse_fork_data(raw: &[u8]) -> ForkData {`
- L540: `fn parse_extents(raw: &[u8]) -> [Extent; 8] {`
- L552: `fn record_slice(node: &[u8], node_size: usize, index: usize) -> Option<(usize, usize)> {`
- L564: `fn decode_utf16be(bytes: &[u8]) -> String {`
- L572: `fn is_safe_entry_name(name: &str) -> bool {`
- L581: `fn create_safe_symlink(target: &str, link_path: &Path, bundle_root: &Path) -> Result<(), DmgError> {`
- L616: `fn apply_posix_mode(path: &Path, mode: u16) {`
- L630: `fn read_u16_be(b: &[u8], off: usize) -> u16 {`
- L635: `fn align_even(n: usize) -> usize {`

### `crates/dmg/src/lib.rs` (6 functions)

- L83: `pub fn is_dmg_path(path: &Path) -> bool {`
- L93: `fn open_hfs_volume(`
- L151: `pub fn inspect_dmg(path: &Path) -> Result<DmgInfo, DmgError> {`
- L165: `pub fn extract_dmg_app(`
- L259: `fn base64_decoder_handles_whitespace_and_padding() {`
- L265: `fn rejects_non_dmg_tiny_file() {`

### `crates/dmg/src/udif.rs` (18 functions)

- L35: `pub fn block_type_name(block_type: u32) -> &'static str {`
- L88: `pub fn byte_len(&self) -> u64 {`
- L94: `pub fn codecs(&self) -> Vec<String> {`
- L110: `pub fn is_hfs_candidate(&self) -> bool {`
- L128: `pub fn from_partition(file: File, trailer: &KolyTrailer, partition: &UdifPartition) -> Self {`
- L150: `pub fn from_raw(file: File, length: u64) -> Self {`
- L163: `pub fn len(&self) -> u64 {`
- L169: `pub fn is_empty(&self) -> bool {`
- L174: `pub fn read_exact_at(&mut self, mut offset: u64, mut dst: &mut [u8]) -> Result<(), DmgError> {`
- L236: `fn find_run(&self, sector: u64) -> Option<usize> {`
- L253: `fn load_run(&mut self, run_idx: usize) -> Result<&[u8], DmgError> {`
- L323: `pub fn has_koly_trailer(path: &Path) -> bool {`
- L341: `pub fn parse_udif(path: &Path) -> Result<(KolyTrailer, Vec<UdifPartition>), DmgError> {`
- L383: `fn parse_blkx_plist(xml: &[u8]) -> Result<Vec<UdifPartition>, DmgError> {`
- L487: `fn parse_mish(id: i64, name: String, data: &[u8]) -> Result<UdifPartition, DmgError> {`
- L534: `pub(crate) fn decode_base64(input: &str) -> Result<Vec<u8>, DmgError> {`
- L565: `pub(crate) fn read_u32_be(b: &[u8], off: usize) -> u32 {`
- L570: `pub(crate) fn read_u64_be(b: &[u8], off: usize) -> u64 {`

## `execution`

### `crates/execution/src/lib.rs` (5 functions)

- L59: `pub fn execute_mapped(`
- L78: `pub fn execute_linked_program(`
- L100: `fn execute_internal(`
- L174: `pub fn execute_mapped(`
- L185: `pub fn execute_linked_program(`

## `foundation`

### `crates/foundation/src/array.rs` (19 functions)

- L5: `pub(crate) extern "C" fn nsarray_empty(_cls: Id, _cmd: Sel) -> Id {`
- L11: `pub(crate) extern "C" fn nsarray_mutable(_cls: Id, _cmd: Sel) -> Id {`
- L15: `pub(crate) extern "C" fn nsarray_count(this: Id, _cmd: Sel) -> usize {`
- L19: `pub(crate) extern "C" fn nsarray_object_at_index(this: Id, _cmd: Sel, idx: usize) -> Id {`
- L25: `pub(crate) extern "C" fn nsarray_add_object(this: Id, _cmd: Sel, obj: Id) {`
- L29: `pub(crate) extern "C" fn nsarray_first_object(this: Id, _cmd: Sel) -> Id {`
- L36: `pub(crate) extern "C" fn nsarray_with_objects_count(`
- L55: `pub(crate) extern "C" fn nsarray_next_object(this: Id, _cmd: Sel) -> Id {`
- L71: `pub(crate) extern "C" fn nsarray_object_enumerator(this: Id, _cmd: Sel) -> Id {`
- L96: `pub(crate) extern "C" fn nsarray_count_by_enumerating(`
- L125: `pub(crate) extern "C" fn nsarray_init(_this: Id, _cmd: Sel) -> Id {`
- L129: `pub(crate) extern "C" fn nsarray_set_object_at_indexed_subscript(this: Id, _cmd: Sel, obj: Id, idx: usize) {`
- L147: `pub(crate) extern "C" fn nsarray_remove_object_at_index(this: Id, _cmd: Sel, idx: usize) {`
- L160: `pub(crate) extern "C" fn nsarray_remove_all_objects(this: Id, _cmd: Sel) {`
- L171: `pub(crate) extern "C" fn nsarray_remove_last_object(this: Id, _cmd: Sel) {`
- L182: `pub(crate) extern "C" fn nsarray_last_object(this: Id, _cmd: Sel) -> Id {`
- L194: `pub(crate) extern "C" fn nsarray_insert_object_at_index(this: Id, _cmd: Sel, obj: Id, idx: usize) {`
- L206: `pub(crate) extern "C" fn nsarray_init_with_capacity(_this: Id, _cmd: Sel, _cap: usize) -> Id {`
- L210: `pub(crate) fn register_nsarray() {`

### `crates/foundation/src/autoreleasepool.rs` (2 functions)

- L3: `pub(crate) fn register_nsautoreleasepool() {`
- L19: `pub extern "C" fn foundation_nslog(format: Id) {`

### `crates/foundation/src/bundle.rs` (3 functions)

- L4: `pub fn lookup_localized_string(`
- L57: `pub(crate) extern "C" fn nsbundle_localized_string(this: Id, _cmd: Sel, key: Id, value: Id, table: Id) -> Id {`
- L73: `pub(crate) fn register_nsbundle() {`

### `crates/foundation/src/classes.rs` (128 functions)

- L65: `pub extern "C" fn foundation_equal_sizes(a: NSSize, b: NSSize) -> bool {`
- L69: `pub extern "C" fn foundation_point_in_rect(p: NSPoint, r: NSRect) -> bool {`
- L76: `pub extern "C" fn foundation_selector_from_string(s: Id) -> Sel {`
- L85: `pub extern "C" fn foundation_string_from_selector(sel: Sel) -> Id {`
- L93: `pub extern "C" fn foundation_string_from_class(cls: Id) -> Id {`
- L101: `pub extern "C" fn foundation_temporary_directory() -> Id {`
- L127: `fn map_tables() -> &'static Mutex<HashMap<usize, MapTableState>> {`
- L131: `fn new_map_table(cls: Id, strong_keys: bool, strong_values: bool) -> Id {`
- L146: `extern "C" fn nsmaptable_weak_to_weak(cls: Id, _cmd: Sel) -> Id {`
- L149: `extern "C" fn nsmaptable_weak_to_strong(cls: Id, _cmd: Sel) -> Id {`
- L152: `extern "C" fn nsmaptable_strong_to_strong(cls: Id, _cmd: Sel) -> Id {`
- L157: `fn map_table_key(key: Id) -> usize {`
- L168: `extern "C" fn nsmaptable_set_object_for_key(this: Id, _cmd: Sel, obj: Id, key: Id) {`
- L213: `extern "C" fn nsmaptable_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {`
- L221: `extern "C" fn nsmaptable_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {`
- L242: `fn enumerators() -> &'static Mutex<HashMap<usize, EnumeratorState>> {`
- L247: `extern "C" fn nsenumerator_next_object(this: Id, _cmd: Sel) -> Id {`
- L260: `fn make_enumerator(items: Vec<usize>) -> Id {`
- L270: `extern "C" fn nsmaptable_key_enumerator(this: Id, _cmd: Sel) -> Id {`
- L280: `extern "C" fn nsmaptable_object_enumerator(this: Id, _cmd: Sel) -> Id {`
- L290: `extern "C" fn nsmaptable_remove_all_objects(this: Id, _cmd: Sel) {`
- L306: `extern "C" fn nsmaptable_count(this: Id, _cmd: Sel) -> usize {`
- L314: `fn errors() -> &'static Mutex<HashMap<usize, ErrorInfo>> {`
- L318: `fn user_defaults() -> &'static Mutex<HashMap<String, usize>> {`
- L322: `extern "C" fn nsdate_now(_cls: Id, _cmd: Sel) -> Id {`
- L328: `extern "C" fn nsdate_time_interval_since_ref(this: Id, _cmd: Sel) -> f64 {`
- L332: `extern "C" fn nsdate_time_interval_since_1970(this: Id, _cmd: Sel) -> f64 {`
- L336: `extern "C" fn nserror_with_domain(`
- L357: `extern "C" fn nserror_code(this: Id, _cmd: Sel) -> isize {`
- L365: `extern "C" fn nserror_domain(this: Id, _cmd: Sel) -> Id {`
- L374: `extern "C" fn nserror_user_info(this: Id, _cmd: Sel) -> Id {`
- L384: `extern "C" fn nsuuid_uuid_string(_this: Id, _cmd: Sel) -> Id {`
- L398: `extern "C" fn nsuuid_singleton(cls: Id, _cmd: Sel) -> Id {`
- L402: `extern "C" fn ns_default_center(cls: Id, _cmd: Sel) -> Id {`
- L432: `fn notification_state() -> &'static Mutex<NotificationState> {`
- L443: `fn notification_name_key(name: Id) -> Option<NotificationNameKey> {`
- L451: `fn notification_names_equal(a: &NotificationNameKey, b: &NotificationNameKey) -> bool {`
- L458: `fn new_notification_token() -> Id {`
- L466: `fn register_notification_observer(observer: NotificationObserver) {`
- L472: `extern "C" fn ns_notif_add_observer_selector(`
- L502: `extern "C" fn ns_notif_add_observer_block(`
- L538: `fn remove_notification_observers(mut predicate: impl FnMut(&NotificationObserver) -> bool) {`
- L563: `extern "C" fn ns_notif_remove_observer(_this: Id, _cmd: Sel, observer: Id) {`
- L571: `extern "C" fn ns_notif_remove_observer_name_object(`
- L605: `fn create_notification_object(name: Id, object: Id, user_info: Id) -> Id {`
- L627: `fn invoke_notification_block(block: usize, notification: Id) {`
- L647: `fn send_notification_to_observer(observer: Id, selector: Sel, notification: Id) {`
- L660: `fn post_notification_impl(name: Id, object: Id, user_info: Id) {`
- L695: `extern "C" fn ns_notif_post_name_object(_this: Id, _cmd: Sel, name: Id, object: Id) {`
- L699: `extern "C" fn ns_notif_post_name_object_user_info(`
- L709: `extern "C" fn ns_notification_name(this: Id, _cmd: Sel) -> Id {`
- L717: `extern "C" fn ns_notification_object(this: Id, _cmd: Sel) -> Id {`
- L729: `extern "C" fn ns_notification_user_info(this: Id, _cmd: Sel) -> Id {`
- L741: `extern "C" fn ns_shared_user_defaults(cls: Id, _cmd: Sel) -> Id {`
- L747: `extern "C" fn ns_user_defaults_init_with_suite(this: Id, _cmd: Sel, _suite: Id) -> Id {`
- L751: `extern "C" fn ns_user_defaults_object_for_key(_this: Id, _cmd: Sel, key: Id) -> Id {`
- L798: `extern "C" fn ns_user_defaults_set_object(_this: Id, _cmd: Sel, val: Id, key: Id) {`
- L817: `extern "C" fn ns_user_defaults_set_bool_for_key(this: Id, cmd: Sel, val: bool, key: Id) {`
- L822: `extern "C" fn ns_user_defaults_remove_object_for_key(this: Id, cmd: Sel, key: Id) {`
- L826: `extern "C" fn ns_user_defaults_register_defaults(_this: Id, _cmd: Sel, dict: Id) {`
- L841: `extern "C" fn ns_user_defaults_dictionary_rep(_this: Id, _cmd: Sel) -> Id {`
- L852: `extern "C" fn ns_user_defaults_persistent_domain(this: Id, cmd: Sel, _name: Id) -> Id {`
- L856: `extern "C" fn ns_user_defaults_bool_for_key(this: Id, cmd: Sel, key: Id) -> bool {`
- L868: `extern "C" fn ns_user_defaults_integer_for_key(this: Id, cmd: Sel, key: Id) -> isize {`
- L881: `extern "C" fn ns_user_defaults_double_for_key(this: Id, cmd: Sel, key: Id) -> f64 {`
- L894: `extern "C" fn ns_user_defaults_synchronize(_this: Id, _cmd: Sel) -> bool {`
- L898: `extern "C" fn ns_noop_void(_this: Id, _cmd: Sel) {}`
- L899: `extern "C" fn ns_noop_id(_this: Id, _cmd: Sel) -> Id {`
- L902: `extern "C" fn ns_main_queue(cls: Id, _cmd: Sel) -> Id {`
- L910: `fn ns_pthread_mutex(this: Id) -> *mut libc::pthread_mutex_t {`
- L925: `extern "C" fn nslock_lock(this: Id, _cmd: Sel) {`
- L930: `extern "C" fn nslock_unlock(this: Id, _cmd: Sel) {`
- L937: `fn json_quote(s: &str) -> String {`
- L956: `pub fn cf_object_to_json(cf: usize, depth: usize) -> String {`
- L1006: `extern "C" fn ns_json_data_with_json_object(`
- L1021: `fn ns_locale_ids() -> &'static Mutex<HashMap<usize, String>> {`
- L1025: `fn locale_id_for(obj: Id) -> String {`
- L1033: `extern "C" fn nslocale_init_with_identifier(this: Id, _cmd: Sel, identifier: Id) -> Id {`
- L1039: `extern "C" fn nslocale_current_locale(_cls: Id, _cmd: Sel) -> Id {`
- L1053: `extern "C" fn nslocale_preferred_languages(_cls: Id, _cmd: Sel) -> Id {`
- L1059: `extern "C" fn nslocale_locale_identifier(this: Id, _cmd: Sel) -> Id {`
- L1064: `extern "C" fn nslocale_language_code(this: Id, _cmd: Sel) -> Id {`
- L1074: `extern "C" fn nslocale_country_code(this: Id, _cmd: Sel) -> Id {`
- L1084: `extern "C" fn nslocale_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {`
- L1103: `extern "C" fn ns_thread_is_main_thread(_this: Id, _cmd: Sel) -> bool {`
- L1108: `extern "C" fn ns_thread_current(cls: Id, _cmd: Sel) -> Id {`
- L1114: `extern "C" fn ns_null_singleton(cls: Id, _cmd: Sel) -> Id {`
- L1126: `extern "C" fn nscfstring_range_of_string(this: Id, _cmd: Sel, needle: Id) -> NSRange {`
- L1152: `extern "C" fn nscfdata_subdata_with_range(this: Id, _cmd: Sel, range: NSRange) -> Id {`
- L1167: `extern "C" fn nscfdictionary_object_enumerator(this: Id, _cmd: Sel) -> Id {`
- L1184: `extern "C" fn ns_assertion_current_handler(cls: Id, _cmd: Sel) -> Id {`
- L1195: `fn skip_ws(&mut self) {`
- L1203: `fn peek(&self) -> Option<u8> {`
- L1207: `fn parse_value(&mut self, depth: usize) -> Option<Id> {`
- L1243: `fn parse_string(&mut self) -> Option<String> {`
- L1309: `fn parse_number(&mut self) -> Option<Id> {`
- L1365: `fn parse_array(&mut self, depth: usize) -> Option<Id> {`
- L1403: `fn parse_object(&mut self, depth: usize) -> Option<Id> {`
- L1435: `extern "C" fn ns_json_object_with_data(`
- L1464: `extern "C" fn nsassertion_handle_failure_fn(`
- L1478: `extern "C" fn nsassertion_handle_failure(`
- L1500: `fn date_formatters() -> &'static Mutex<HashMap<usize, DateFormatterState>> {`
- L1505: `extern "C" fn nsdate_formatter_set_date_style(this: Id, _cmd: Sel, style: usize) {`
- L1511: `extern "C" fn nsdate_formatter_date_style(this: Id, _cmd: Sel) -> usize {`
- L1519: `extern "C" fn nsdate_formatter_set_time_style(this: Id, _cmd: Sel, style: usize) {`
- L1525: `extern "C" fn nsdate_formatter_time_style(this: Id, _cmd: Sel) -> usize {`
- L1533: `extern "C" fn nsdate_formatter_set_format(this: Id, _cmd: Sel, fmt: Id) {`
- L1540: `extern "C" fn nsdate_formatter_string_from_date(this: Id, _cmd: Sel, _date: Id) -> Id {`
- L1579: `extern "C" fn nsdate_formatter_date_format(this: Id, _cmd: Sel) -> Id {`
- L1605: `extern "C" fn nsdate_formatter_set_locale(_this: Id, _cmd: Sel, _locale: Id) {}`
- L1607: `extern "C" fn nsdate_formatter_format_from_template(`
- L1629: `pub fn register_extended_foundation_classes() {`
- L1737: `extern "C" fn ns_obs_noop(_this: Id, _cmd: Sel, _obs: Id, _kp: Id, _opts: usize, _ctx: usize) {}`
- L1833: `extern "C" fn ns_init_with_mach(this: Id, _cmd: Sel, _name: Id, _opts: usize) -> Id {`
- L1836: `extern "C" fn ns_ret_false(_this: Id, _cmd: Sel, _p: usize, _err: *mut Id) -> bool {`
- L2222: `extern "C" fn ns_attr_str_init_with_string_attrs(`
- L2251: `fn ns_timers() -> &'static Mutex<HashMap<usize, NsTimerEntry>> {`
- L2255: `extern "C" fn ns_timer_callout(_cf_timer: *mut c_void, info: *mut c_void) {`
- L2274: `extern "C" fn ns_timer_invalidate(this: Id, _cmd: Sel) {`
- L2287: `extern "C" fn ns_timer_is_valid(this: Id, _cmd: Sel) -> bool {`
- L2294: `extern "C" fn ns_timer_user_info(this: Id, _cmd: Sel) -> Id {`
- L2301: `extern "C" fn ns_timer_fire(this: Id, _cmd: Sel) {`
- L2304: `extern "C" fn ns_timer_scheduled(`
- L2486: `extern "C" fn nstask_ret_false(_this: Id, _cmd: Sel) -> bool {`
- L2489: `extern "C" fn nstask_term_status(_this: Id, _cmd: Sel) -> i32 {`
- L2492: `extern "C" fn nstask_launch_return_error(_this: Id, _cmd: Sel, out_err: *mut Id) -> bool {`
- L2501: `extern "C" fn ns_filehandle_null_device(cls: Id, _cmd: Sel) -> Id {`
- L2504: `extern "C" fn ns_filehandle_empty_data(_this: Id, _cmd: Sel) -> Id {`

### `crates/foundation/src/data.rs` (20 functions)

- L5: `pub(crate) extern "C" fn nsdata_with_bytes(_cls: Id, _cmd: Sel, bytes: *const u8, len: usize) -> Id {`
- L11: `pub(crate) extern "C" fn nsdata_with_bytes_no_copy_free(`
- L28: `pub(crate) extern "C" fn nsdata_with_bytes_no_copy(_cls: Id, _cmd: Sel, bytes: *mut u8, len: usize) -> Id {`
- L32: `pub(crate) extern "C" fn nsdata_length(this: Id, _cmd: Sel) -> usize {`
- L36: `pub(crate) extern "C" fn nsdata_bytes(this: Id, _cmd: Sel) -> *const u8 {`
- L40: `pub(crate) extern "C" fn nsdata_init(_this: Id, _cmd: Sel) -> Id {`
- L44: `pub(crate) extern "C" fn nsdata_with_capacity(_cls: Id, _cmd: Sel, capacity: usize) -> Id {`
- L48: `pub(crate) extern "C" fn nsdata_with_length(_cls: Id, _cmd: Sel, length: usize) -> Id {`
- L55: `pub(crate) extern "C" fn nsdata_init_with_capacity(_this: Id, _cmd: Sel, capacity: usize) -> Id {`
- L59: `pub(crate) extern "C" fn nsdata_init_with_length(_this: Id, _cmd: Sel, length: usize) -> Id {`
- L63: `pub(crate) extern "C" fn nsdata_init_with_bytes(_this: Id, _cmd: Sel, bytes: *const u8, len: usize) -> Id {`
- L67: `pub(crate) extern "C" fn nsdata_get_bytes_length(this: Id, _cmd: Sel, buffer: *mut u8, length: usize) {`
- L79: `pub(crate) extern "C" fn nsdata_get_bytes_range(`
- L98: `pub(crate) extern "C" fn nsdata_append_bytes(this: Id, _cmd: Sel, bytes: *const u8, length: usize) {`
- L102: `pub(crate) extern "C" fn nsdata_append_data(this: Id, _cmd: Sel, other: Id) {`
- L113: `pub(crate) extern "C" fn nsdata_mutable_bytes(this: Id, _cmd: Sel) -> *mut u8 {`
- L122: `pub(crate) extern "C" fn nsdata_set_length(this: Id, _cmd: Sel, length: usize) {`
- L130: `pub(crate) extern "C" fn nsdata_increase_length_by(this: Id, _cmd: Sel, extra: usize) {`
- L138: `pub(crate) extern "C" fn nsdata_subdata_with_range(this: Id, _cmd: Sel, location: usize, length: usize) -> Id {`
- L152: `pub(crate) fn register_nsdata() {`

### `crates/foundation/src/dictionary.rs` (21 functions)

- L5: `pub(crate) extern "C" fn nsdict_mutable(_cls: Id, _cmd: Sel) -> Id {`
- L9: `pub(crate) extern "C" fn nsdict_init(_this: Id, _cmd: Sel) -> Id {`
- L13: `pub(crate) extern "C" fn nsdict_init_with_capacity(_this: Id, _cmd: Sel, cap: usize) -> Id {`
- L17: `pub(crate) extern "C" fn nsdict_init_with_dictionary(_this: Id, _cmd: Sel, other: Id) -> Id {`
- L35: `pub(crate) extern "C" fn nsdict_with_dictionary(cls: Id, _cmd: Sel, other: Id) -> Id {`
- L39: `pub(crate) extern "C" fn nsdict_init_with_contents_of_file(_this: Id, _cmd: Sel, path: Id) -> Id {`
- L44: `pub(crate) extern "C" fn nsdict_with_contents_of_file(_cls: Id, _cmd: Sel, path: Id) -> Id {`
- L48: `pub(crate) extern "C" fn nsdict_count(this: Id, _cmd: Sel) -> usize {`
- L52: `pub(crate) extern "C" fn nsdict_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {`
- L58: `pub(crate) extern "C" fn nsdict_set_object_for_key(this: Id, _cmd: Sel, obj: Id, key: Id) {`
- L62: `pub(crate) extern "C" fn nsdict_set_value_for_key(this: Id, _cmd: Sel, val: Id, key: Id) {`
- L70: `pub(crate) extern "C" fn nsdict_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {`
- L74: `pub(crate) extern "C" fn nsdict_remove_all_objects(this: Id, _cmd: Sel) {`
- L78: `pub(crate) extern "C" fn nsdict_all_keys(this: Id, _cmd: Sel) -> Id {`
- L97: `pub(crate) extern "C" fn nsdict_with_objects_for_keys_count(`
- L125: `pub(crate) extern "C" fn nsdict_enumerate_keys_and_objects_using_block(`
- L155: `pub(crate) extern "C" fn nsarray_subarray_with_range(this: Id, _cmd: Sel, loc: usize, len: usize) -> Id {`
- L178: `pub(crate) extern "C" fn nsdict_file_modification_date(this: Id, _cmd: Sel) -> Id {`
- L188: `pub(crate) extern "C" fn nsdict_file_creation_date(this: Id, _cmd: Sel) -> Id {`
- L196: `pub(crate) extern "C" fn nsdict_file_size(this: Id, _cmd: Sel) -> u64 {`
- L210: `pub(crate) fn register_nsdictionary() {`

### `crates/foundation/src/filemanager.rs` (5 functions)

- L3: `pub(crate) fn register_nsfilemanager() {`
- L42: `pub(crate) extern "C" fn nsfm_create_directory_at_path(`
- L59: `pub(crate) extern "C" fn nsfm_create_directory_at_url(`
- L84: `pub(crate) extern "C" fn nsautoreleasepool_init(this: Id, _cmd: Sel) -> Id {`
- L89: `pub(crate) extern "C" fn nsautoreleasepool_drain(_this: Id, _cmd: Sel) {`

### `crates/foundation/src/lib.rs` (8 functions)

- L68: `pub fn ensure_foundation_initialized() {`
- L93: `pub fn resolve_foundation_symbol(symbol_name: &str) -> Option<usize> {`
- L183: `fn foundation_const_slot(name: &'static str) -> usize {`
- L195: `extern "C" fn foundation_user_name() -> Id {`
- L202: `extern "C" fn foundation_home_directory_for_user(_user: Id) -> Id {`
- L206: `extern "C" fn foundation_mouse_in_rect(`
- L220: `fn foundation_nsstring_and_nsarray_msg_send_work() {`
- L248: `fn search_path_returns_downloads_directory() {`

### `crates/foundation/src/number.rs` (16 functions)

- L5: `pub(crate) extern "C" fn nsnumber_with_int(_cls: Id, _cmd: Sel, v: i32) -> Id {`
- L12: `pub(crate) extern "C" fn nsnumber_with_integer(_cls: Id, _cmd: Sel, v: isize) -> Id {`
- L19: `pub(crate) extern "C" fn nsnumber_with_uint(_cls: Id, _cmd: Sel, v: u32) -> Id {`
- L26: `pub(crate) extern "C" fn nsnumber_with_bool(_cls: Id, _cmd: Sel, v: bool) -> Id {`
- L32: `pub(crate) extern "C" fn nsnumber_with_float(_cls: Id, _cmd: Sel, v: f32) -> Id {`
- L39: `pub(crate) extern "C" fn nsnumber_with_double(_cls: Id, _cmd: Sel, v: f64) -> Id {`
- L45: `pub(crate) extern "C" fn nsnumber_double_value(this: Id, _cmd: Sel) -> f64 {`
- L53: `pub(crate) extern "C" fn nsnumber_float_value(this: Id, _cmd: Sel) -> f32 {`
- L57: `pub(crate) extern "C" fn nsnumber_char_value(this: Id, _cmd: Sel) -> i8 {`
- L61: `pub(crate) extern "C" fn nsnumber_string_value(this: Id, _cmd: Sel) -> Id {`
- L77: `pub(crate) extern "C" fn nsnumber_objc_type(this: Id, _cmd: Sel) -> *const std::ffi::c_char {`
- L85: `pub(crate) extern "C" fn nsnumber_is_equal_to_number(this: Id, _cmd: Sel, other: Id) -> bool {`
- L114: `pub(crate) extern "C" fn nsnumber_bool_value(this: Id, _cmd: Sel) -> i32 {`
- L121: `pub(crate) extern "C" fn nsnumber_int_value(this: Id, _cmd: Sel) -> i32 {`
- L129: `pub(crate) extern "C" fn nsnumber_integer_value(this: Id, _cmd: Sel) -> isize {`
- L137: `pub(crate) fn register_nsnumber() {`

### `crates/foundation/src/plist.rs` (5 functions)

- L22: `fn build_scalar(tag: &str, text: &str) -> usize {`
- L39: `fn push_value(stack: &mut [Frame], value: usize) {`
- L54: `fn finish_container(frame: Frame) -> usize {`
- L80: `pub fn parse_plist_file(path: &Path) -> Option<Id> {`
- L87: `pub fn parse_plist_xml(xml: &str) -> Option<Id> {`

### `crates/foundation/src/process.rs` (18 functions)

- L3: `pub(crate) extern "C" fn nsprocessinfo_process_info(cls: Id, _cmd: Sel) -> Id {`
- L7: `pub(crate) extern "C" fn nsprocessinfo_system_uptime(_this: Id, _cmd: Sel) -> f64 {`
- L14: `pub(crate) extern "C" fn nsprocessinfo_proc_count(_this: Id, _cmd: Sel) -> usize {`
- L20: `pub(crate) extern "C" fn nsprocessinfo_os_ver(_this: Id, _cmd: Sel) -> Id {`
- L26: `pub(crate) extern "C" fn nsprocessinfo_arguments(_this: Id, _cmd: Sel) -> Id {`
- L43: `pub(crate) extern "C" fn nsprocessinfo_operating_system_version(`
- L54: `pub(crate) extern "C" fn nsprocessinfo_is_os_at_least(`
- L62: `pub(crate) extern "C" fn nsprocessinfo_environment(_this: Id, _cmd: Sel) -> Id {`
- L72: `pub(crate) fn register_nsprocessinfo() {`
- L115: `pub(crate) extern "C" fn nsfm_default(cls: Id, _cmd: Sel) -> Id {`
- L119: `pub(crate) extern "C" fn nsfm_file_exists_at_path(_this: Id, _cmd: Sel, path: Id) -> bool {`
- L126: `pub(crate) extern "C" fn nsfm_file_exists_at_path_is_dir(`
- L144: `fn resolve_search_path_directory(directory: usize) -> std::path::PathBuf {`
- L169: `pub extern "C" fn foundation_search_path_for_directories_in_domains(`
- L196: `pub extern "C" fn foundation_home_directory() -> Id {`
- L201: `pub(crate) extern "C" fn nsfm_urls_for_directory(`
- L278: `pub(crate) extern "C" fn nsfm_enumerator_at_url(`
- L309: `pub(crate) extern "C" fn nsfm_attributes_of_item(_this: Id, _cmd: Sel, path: Id, error: *mut Id) -> Id {`

### `crates/foundation/src/string.rs` (17 functions)

- L5: `pub(crate) extern "C" fn nsstring_path_with_components(_cls: Id, _cmd: Sel, components: Id) -> Id {`
- L18: `pub(crate) extern "C" fn nsstring_string_with_utf8(_cls: Id, _cmd: Sel, cstr: *const c_char) -> Id {`
- L27: `pub(crate) extern "C" fn nsstring_init_with_utf8(_this: Id, _cmd: Sel, cstr: *const c_char) -> Id {`
- L31: `pub(crate) extern "C" fn nsstring_utf8_string(this: Id, _cmd: Sel) -> *const c_char {`
- L46: `pub(crate) extern "C" fn nsstring_length(this: Id, _cmd: Sel) -> usize {`
- L50: `pub(crate) extern "C" fn nsstring_is_equal_to_string(this: Id, _cmd: Sel, other: Id) -> bool {`
- L60: `pub(crate) extern "C" fn nsstring_string_by_appending_string(this: Id, _cmd: Sel, other: Id) -> Id {`
- L66: `pub(crate) extern "C" fn nsstring_description(this: Id, _cmd: Sel) -> Id {`
- L70: `pub(crate) extern "C" fn cf_retain_imp(this: Id, _cmd: Sel) -> Id {`
- L74: `pub(crate) extern "C" fn cf_release_imp(this: Id, _cmd: Sel) {`
- L78: `pub(crate) extern "C" fn nsstring_init_with_bytes(`
- L108: `pub(crate) extern "C" fn nsstring_init_with_bytes_no_copy(`
- L123: `pub(crate) extern "C" fn nsstring_data_using_encoding(this: Id, _cmd: Sel, encoding: usize) -> Id {`
- L145: `pub(crate) extern "C" fn nsstring_data_using_encoding_lossy(`
- L154: `pub(crate) extern "C" fn nsstring_string_with_format(_cls: Id, _cmd: Sel, fmt: Id) -> Id {`
- L161: `pub(crate) extern "C" fn nsstring_trim_chars_in_set(this: Id, _cmd: Sel, _charset: Id) -> Id {`
- L166: `pub(crate) fn register_nsstring() {`

### `crates/foundation/src/url.rs` (26 functions)

- L5: `pub(crate) extern "C" fn nsurl_file_url_with_path(_cls: Id, _cmd: Sel, path: Id) -> Id {`
- L11: `pub(crate) extern "C" fn nsurl_path(this: Id, _cmd: Sel) -> Id {`
- L21: `pub(crate) extern "C" fn nsurl_file_system_representation(this: Id, _cmd: Sel) -> *const c_char {`
- L36: `pub(crate) extern "C" fn nsurl_path_extension(this: Id, _cmd: Sel) -> Id {`
- L46: `pub(crate) extern "C" fn nsurl_appending_path_component(this: Id, _cmd: Sel, component: Id) -> Id {`
- L57: `pub(crate) extern "C" fn nsurl_appending_path_component_dir(`
- L78: `pub(crate) fn register_nsurl() {`
- L108: `pub(crate) extern "C" fn nsbundle_main(_cls: Id, _cmd: Sel) -> Id {`
- L112: `pub(crate) extern "C" fn nsbundle_bundle_path(this: Id, _cmd: Sel) -> Id {`
- L119: `pub(crate) extern "C" fn nsbundle_info_dictionary(this: Id, _cmd: Sel) -> Id {`
- L185: `pub(crate) extern "C" fn nsbundle_object_for_info_key(this: Id, _cmd: Sel, key: Id) -> Id {`
- L209: `pub(crate) extern "C" fn nsbundle_path_for_resource_of_type(this: Id, _cmd: Sel, name: Id, ext: Id) -> Id {`
- L256: `pub(crate) extern "C" fn nsbundle_image_for_resource(this: Id, _cmd: Sel, name: Id) -> Id {`
- L329: `fn enclosing_bundle_dir(image_path: &str) -> Option<std::path::PathBuf> {`
- L344: `fn bundle_for_path(path: &std::path::Path) -> Id {`
- L363: `pub(crate) extern "C" fn nsbundle_for_class(_cls: Id, _cmd: Sel, cls_obj: Id) -> Id {`
- L374: `pub(crate) extern "C" fn nsbundle_bundle_identifier(this: Id, _cmd: Sel) -> Id {`
- L380: `pub(crate) extern "C" fn nsbundle_with_url(_cls: Id, _cmd: Sel, url: Id) -> Id {`
- L395: `pub(crate) extern "C" fn nsbundle_bundle_url(this: Id, _cmd: Sel) -> Id {`
- L410: `pub(crate) extern "C" fn nsbundle_private_frameworks_url(this: Id, _cmd: Sel) -> Id {`
- L426: `pub(crate) extern "C" fn nsbundle_load(_this: Id, _cmd: Sel) -> bool {`
- L430: `pub(crate) extern "C" fn nsbundle_is_loaded(_this: Id, _cmd: Sel) -> bool {`
- L434: `pub(crate) extern "C" fn nsbundle_with_identifier(_cls: Id, _cmd: Sel, identifier: Id) -> Id {`
- L465: `pub(crate) fn decode_strings_file(bytes: &[u8]) -> String {`
- L483: `fn parse_quoted_string(chars: &[char], i: &mut usize) -> Option<String> {`
- L513: `pub(crate) fn parse_dot_strings(text: &str) -> HashMap<String, String> {`

## `graphics`

### `crates/graphics/src/gpu.rs` (12 functions)

- L32: `fn block_on<F: Future>(future: F) -> F::Output {`
- L35: `fn wake(self: Arc<Self>) {`
- L38: `fn wake_by_ref(self: &Arc<Self>) {`
- L60: `fn vs(@builtin(vertex_index) index: u32) -> VsOut {`
- L74: `fn fs(in: VsOut) -> @location(0) vec4<f32> {`
- L101: `pub fn new(`
- L212: `pub fn size(&self) -> (u32, u32) {`
- L218: `pub fn format(&self) -> wgpu::TextureFormat {`
- L223: `pub fn resize(&mut self, width: u32, height: u32) {`
- L233: `fn ensure_upload(&mut self, width: u32, height: u32) {`
- L280: `pub fn present_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), GpuError> {`
- L353: `pub fn wait_idle(&self) {`

### `crates/graphics/src/lib.rs` (15 functions)

- L30: `pub fn from_f64(r: f64, g: f64, b: f64, a: f64) -> Self {`
- L57: `pub fn new(width: usize, height: usize) -> Self {`
- L68: `pub fn width(&self) -> usize {`
- L73: `pub fn height(&self) -> usize {`
- L78: `pub fn pixels(&self) -> &[u32] {`
- L82: `pub fn pixels_mut(&mut self) -> &mut [u32] {`
- L87: `pub fn resize(&mut self, width: usize, height: usize) {`
- L98: `pub fn clear(&mut self, color: RgbaColor) {`
- L103: `pub fn blend_pixel(&mut self, x: isize, y: isize, color: RgbaColor) {`
- L128: `pub fn fill_rect(&mut self, x: isize, y: isize, w: isize, h: isize, color: RgbaColor) {`
- L156: `pub fn stroke_rect(`
- L174: `pub fn copy_rgba8_into(&self, dst: &mut Vec<u8>) {`
- L184: `pub fn copy_into_slice(&self, dst: &mut [u32]) {`
- L190: `pub fn write_ppm(&self, path: &std::path::Path) -> std::io::Result<()> {`
- L208: `fn fills_and_clips_framebuffer_rectangles() {`

### `crates/graphics/src/vsync.rs` (4 functions)

- L16: `fn clock() -> &'static (Mutex<Clock>, Condvar) {`
- L30: `pub fn notify_frame_presented() {`
- L44: `pub fn wait_for_next_tick(timeout: Duration) -> Duration {`
- L64: `pub fn presented_frames() -> u64 {`

## `linker`

### `crates/linker/src/compat_stubs.rs` (5 functions)

- L19: `extern "C" fn compat_stub_zero() -> usize {`
- L421: `fn constant_slots() -> &'static HashMap<&'static str, usize> {`
- L435: `fn stub_set() -> &'static HashSet<&'static str> {`
- L442: `pub fn resolve_compat_stub(symbol_name: &str) -> Option<usize> {`
- L458: `fn resolves_constants_and_functions() {`

### `crates/linker/src/compatibility.rs` (7 functions)

- L29: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- L88: `pub fn analyze_compatibility(entry_path: &Path) -> Result<CompatibilityReport, LinkerError> {`
- L206: `fn scan_recursive(`
- L299: `fn guest_export_exists(units: &[ScannedUnit], unit_idx: usize, symbol: &str, depth: usize) -> bool {`
- L335: `fn categorize_missing_symbol(symbol: &str, library: &str) -> &'static str {`
- L403: `fn aggregate_gaps<'a>(items: impl Iterator<Item = (&'a String, &'a String)>) -> Vec<CategoryGap> {`
- L428: `fn compatibility_categorizes_symbol_buckets() {`

### `crates/linker/src/exports.rs` (4 functions)

- L24: `pub(crate) fn read_uleb128(stream: &[u8], pos: &mut usize) -> Result<u64, LinkerError> {`
- L43: `pub(crate) fn read_sleb128(stream: &[u8], pos: &mut usize) -> Result<i64, LinkerError> {`
- L66: `pub fn parse_export_trie(trie: &[u8]) -> Result<HashMap<String, ExportTarget>, LinkerError> {`
- L75: `fn walk_node(`

### `crates/linker/src/lazy_trap.rs` (3 functions)

- L36: `fn trap_pool() -> &'static Mutex<TrapPool> {`
- L49: `extern "C" fn unloved_lazy_symbol_trap(meta_ptr: *const LazyTrapMeta) -> ! {`
- L67: `pub fn allocate_lazy_missing_stub(library: &str, symbol: &str) -> usize {`

### `crates/linker/src/lib.rs` (48 functions)

- L102: `pub fn arena_range(&self) -> (usize, usize) {`
- L107: `pub fn main_image(&self) -> &MappedImage {`
- L112: `pub fn initializers(&self) -> &[usize] {`
- L117: `pub fn executable_ranges(&self) -> &[(usize, usize)] {`
- L122: `pub fn loaded_image_count(&self) -> usize {`
- L136: `pub fn new() -> Self {`
- L141: `pub fn register(&mut self, name: impl Into<String>, addr: usize) {`
- L146: `pub fn resolve(&self, library: &str, symbol: &str) -> Option<usize> {`
- L220: `pub(crate) fn is_hle_system_library(library: &str) -> bool {`
- L230: `pub(crate) fn is_hle_framework(library: &str) -> bool {`
- L294: `fn default() -> Self {`
- L301: `pub fn new() -> Self {`
- L304: `extern "C" fn retain_void(p: *mut std::ffi::c_void) -> *mut std::ffi::c_void {`
- L307: `extern "C" fn release_void(p: *mut std::ffi::c_void) {`
- L325: `pub fn resolver_mut(&mut self) -> &mut SymbolResolver {`
- L331: `pub fn load_and_link(`
- L539: `fn load_unit_recursive(`
- L653: `fn resolve(&self, lib_ordinal: i32, symbol: &str) -> Option<usize> {`
- L678: `fn resolve_in_unit(&self, unit_idx: usize, symbol: &str, depth: usize) -> Option<usize> {`
- L721: `pub(crate) fn expand_dyld_variables(`
- L741: `fn is_macho_file(path: &Path) -> bool {`
- L759: `fn resolve_candidate_file(candidate: &Path) -> Option<PathBuf> {`
- L777: `pub(crate) fn resolve_dylib_path(`
- L819: `pub(crate) fn read_x86_64_macho_file(path: &Path) -> Result<(MachOImage, Vec<u8>), LinkerError> {`
- L852: `pub(crate) fn extract_exports(`
- L897: `fn setup_tlv_for_unit(`
- L945: `fn realize_objc_for_unit(image: &MachOImage, mapped: &MappedImage, image_path: Option<&str>) {`
- L967: `fn collect_initializers(`
- L1000: `pub fn link_image(`
- L1057: `fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {`
- L1062: `fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {`
- L1067: `fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {`
- L1074: `fn read_cstr(buf: &[u8], off: usize) -> Option<String> {`
- L1081: `fn apply_chained_fixups_with_guest(`
- L1248: `fn parse_chained_imports(`
- L1333: `fn apply_dyld_info_opcodes_with_guest(`
- L1377: `fn run_rebase_opcodes(`
- L1450: `fn apply_rebase_at(`
- L1475: `fn run_bind_opcodes(`
- L1616: `fn apply_bind_at(`
- L1659: `fn dependency_name(image: &MachOImage, lib_ordinal: i32) -> &str {`
- L1671: `fn resolve_import_address(`
- L1706: `fn symbol_resolver_binds_libsystem_mach_and_network() {`
- L1749: `fn guest_dl_handle_registry() -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>`
- L1756: `extern "C" fn guest_macho_dlopen(`
- L1881: `extern "C" fn guest_macho_dlsym(`
- L1915: `pub fn install_guest_dl_hooks() {`
- L1940: `extern "C" fn safe_malloc_size(ptr: *const std::ffi::c_void) -> usize {`

### `crates/linker/src/libcxx.rs` (26 functions)

- L30: `fn is_long(&self) -> bool {`
- L34: `fn as_long(&self) -> LibcxxLongString {`
- L38: `fn as_vec(&self) -> Vec<u8> {`
- L52: `fn write_bytes(&mut self, data: &[u8]) {`
- L102: `extern "C" fn str_append_cstr(this: *mut LibcxxString, s: *const c_char) -> *mut LibcxxString {`
- L118: `extern "C" fn str_append_buf(this: *mut LibcxxString, s: *const u8, n: usize) -> *mut LibcxxString {`
- L131: `extern "C" fn str_assign_cstr(this: *mut LibcxxString, s: *const c_char) -> *mut LibcxxString {`
- L144: `extern "C" fn str_assign_buf(this: *mut LibcxxString, s: *const u8, n: usize) -> *mut LibcxxString {`
- L157: `extern "C" fn str_push_back(this: *mut LibcxxString, ch: c_char) {`
- L167: `extern "C" fn str_resize(this: *mut LibcxxString, n: usize, ch: c_char) {`
- L177: `extern "C" fn str_erase(this: *mut LibcxxString, pos: usize, n: usize) -> *mut LibcxxString {`
- L191: `extern "C" fn str_copy_assign(`
- L203: `extern "C" fn str_substr_ctor(`
- L224: `extern "C" fn str_concat_cstr_lhs(`
- L247: `extern "C" fn cxx_new(size: usize) -> *mut c_void {`
- L251: `extern "C" fn cxx_delete(p: *mut c_void) {`
- L257: `extern "C" fn cxx_ostream_chain(this: *mut c_void) -> *mut c_void {`
- L261: `extern "C" fn cxx_guard_acquire(guard: *mut u64) -> c_int {`
- L269: `extern "C" fn cxx_guard_release(guard: *mut u64) {`
- L275: `extern "C" fn cxx_sort_u64(begin: *mut u64, end: *mut u64, _comp: *const c_void) {`
- L286: `extern "C" fn cxx_this_thread_sleep_for(ns_ptr: *const i64) {`
- L302: `extern "C" fn cxx_terminate() -> ! {`
- L306: `extern "C" fn cxx_noop() {}`
- L310: `pub fn resolve_libcxx_symbol(norm: &str) -> Option<usize> {`
- L382: `fn libcxx_string_sso_and_heap_append() {`
- L399: `fn libcxx_sort_u64_sorts_in_place() {`

### `crates/linker/src/stats_hle.rs` (65 functions)

- L20: `extern "C" fn ret_zero() -> usize {`
- L23: `fn hle_zero(_symbol: &str) -> usize {`
- L27: `extern "C" fn ret_one() -> usize {`
- L30: `extern "C" fn ret_true() -> bool {`
- L33: `extern "C" fn ret_neg1() -> c_int {`
- L36: `extern "C" fn ret_unit() {}`
- L57: `extern "C" fn ca_transform_identity() -> CaTransform3D {`
- L61: `extern "C" fn cg_display_screen_size(_display: u32) -> CgSize {`
- L65: `extern "C" fn cg_display_mode_width(_mode: *const c_void) -> usize {`
- L68: `extern "C" fn cg_display_mode_height(_mode: *const c_void) -> usize {`
- L71: `extern "C" fn cg_display_mode_refresh(_mode: *const c_void) -> f64 {`
- L74: `extern "C" fn cg_window_level(_key: c_int) -> c_int {`
- L77: `extern "C" fn cg_display_is_main(display: u32) -> bool {`
- L81: `extern "C" fn os_memory_barrier() {`
- L85: `extern "C" fn exp10_fn(x: f64) -> f64 {`
- L89: `unsafe extern "C" fn fdopen_fn(fd: c_int, mode: *const c_char) -> *mut c_void {`
- L93: `extern "C" fn cf_dict_mutable_copy(`
- L101: `unsafe extern "C" fn ns_class_from_string(name: *const c_void) -> *const c_void {`
- L113: `pub fn read_linux_thermal_sensors() -> Vec<(String, f64)> {`
- L166: `unsafe extern "C" fn io_service_matching(name: *const c_char) -> *const c_void {`
- L180: `unsafe extern "C" fn io_service_name_matching(name: *const c_char) -> *const c_void {`
- L194: `unsafe extern "C" fn io_bsd_name_matching(`
- L213: `unsafe extern "C" fn io_service_get_matching_services(`
- L236: `unsafe extern "C" fn io_service_open(`
- L253: `extern "C" fn iops_copy_power_sources_info() -> *const c_void {`
- L304: `extern "C" fn iops_copy_power_sources_list(blob: *const c_void) -> *const c_void {`
- L312: `extern "C" fn iops_get_power_source_description(`
- L320: `extern "C" fn sc_network_interface_copy_all() -> *const c_void {`
- L334: `extern "C" fn sc_network_interface_bsd_name(iface: *const c_void) -> *const c_void {`
- L338: `extern "C" fn sc_network_interface_mac(iface: *const c_void) -> *const c_void {`
- L353: `extern "C" fn sc_network_interface_type(iface: *const c_void) -> *const c_void {`
- L365: `extern "C" fn sc_network_interface_localized(iface: *const c_void) -> *const c_void {`
- L369: `extern "C" fn da_disk_get_bsd_name(_disk: *const c_void) -> *const c_char {`
- L380: `extern "C" fn swift_double_init_string(a: u64, b: u64) -> OptDouble {`
- L394: `extern "C" fn swift_double_write_to() {}`
- L399: `extern "C" fn swift_str_index_after(idx: u64) -> u64 {`
- L402: `extern "C" fn swift_str_index_before(idx: u64) -> u64 {`
- L405: `extern "C" fn swift_str_index_offset(idx: u64, off: isize) -> u64 {`
- L411: `extern "C" fn swift_str_utf8_distance(from: u64, to: u64) -> isize {`
- L414: `extern "C" fn swift_str_empty() -> unloved_swift::overlays::SwiftString {`
- L417: `extern "C" fn swift_ioret_error() -> i32 {`
- L420: `extern "C" fn swift_ioret_not_found() -> i32 {`
- L423: `extern "C" fn swift_ioret_bad_arg() -> i32 {`
- L426: `extern "C" fn swift_ns_not_found() -> isize {`
- L429: `extern "C" fn swift_objc_selector_init(a: u64, b: u64) -> *const c_void {`
- L439: `extern "C" fn swift_date_add_interval(t: f64, dt: f64) -> f64 {`
- L442: `extern "C" fn swift_date_from_1970(secs: f64) -> f64 {`
- L445: `extern "C" fn swift_cgfloat_to_nsnumber(val: f64) -> *const c_void {`
- L449: `extern "C" fn swift_date_lt(a: f64, b: f64) -> bool {`
- L452: `extern "C" fn swift_hasher_hash_bytes(seed: isize, bytes: u64, count: isize) -> isize {`
- L464: `extern "C" fn swift_dict_remove_all() {}`
- L465: `extern "C" fn swift_find_string_switch_case() -> isize {`
- L468: `extern "C" fn swift_cmdline_arguments() -> usize {`
- L472: `extern "C" fn swift_strtod_clocale(s: *const c_char, end: *mut *mut c_char) -> f64 {`
- L479: `unsafe extern "C" fn swift_dynamic_cast_class_uncond(`
- L489: `extern "C" fn swift_project_box(obj: *mut c_void) -> *mut c_void {`
- L497: `extern "C" fn cstring_empty() -> *const c_char {`
- L501: `extern "C" fn cf_uuid_create_string(_alloc: *const c_void, _uuid: *const c_void) -> *const c_void {`
- L506: `fn cf_const_slot(name: &'static str) -> usize {`
- L533: `pub fn resolve_stats_hle_symbol(symbol: &str) -> Option<usize> {`
- L537: `fn resolve_stats_hle_symbol_inner(symbol: &str) -> Option<usize> {`
- L924: `fn sc_network_interface_lists_linux_interfaces() {`
- L930: `fn iops_power_sources_returns_valid_cfarray() {`
- L936: `fn linux_thermal_sensors_never_panics() {`
- L945: `fn resolves_stats_libcxx_and_iokit_symbols() {`

## `loader`

### `crates/loader/src/lib.rs` (27 functions)

- L62: `pub fn reserve(total_len: usize) -> Result<Arc<Self>, LoaderError> {`
- L87: `fn alloc_slice(&self, len: usize) -> Result<*mut u8, LoaderError> {`
- L118: `pub fn base_addr(&self) -> usize {`
- L123: `pub fn total_len(&self) -> usize {`
- L129: `fn drop(&mut self) {`
- L157: `pub fn validate(image: &MachOImage) -> Result<(), LoaderError> {`
- L193: `pub fn load(image: &MachOImage, bytes: &[u8]) -> Result<Self, LoaderError> {`
- L198: `pub fn load_in_arena(`
- L206: `fn load_internal(`
- L371: `pub fn finalize_protections(&self) -> Result<(), LoaderError> {`
- L389: `pub fn resolve_guest_va(&self, preferred_vmaddr: u64) -> Option<*mut u8> {`
- L401: `pub fn read_u64_at_guest_va(&self, preferred_vmaddr: u64) -> Result<u64, LoaderError> {`
- L414: `pub fn write_u64_at_guest_va(`
- L433: `pub fn write_u64_at_image_offset(`
- L455: `pub fn read_u64_at_image_offset(&self, image_offset: usize) -> Result<u64, LoaderError> {`
- L471: `pub fn base_addr(&self) -> usize {`
- L476: `pub fn mapped_len(&self) -> usize {`
- L481: `pub fn preferred_base(&self) -> u64 {`
- L486: `pub fn slide(&self) -> i64 {`
- L491: `pub fn entry_va(&self) -> usize {`
- L496: `pub fn uses_main_entry(&self) -> bool {`
- L501: `pub fn segments(&self) -> &[MappedSegment] {`
- L506: `pub fn executable_ranges(&self) -> &[(usize, usize)] {`
- L512: `fn drop(&mut self) {`
- L522: `fn host_page_size() -> usize {`
- L532: `fn align_up(val: usize, align: usize) -> usize {`
- L537: `fn darwin_prot_to_linux(prot: u32) -> libc::c_int {`

## `mach`

### `crates/mach/src/host_stats.rs` (10 functions)

- L25: `fn parse_meminfo_kb() -> (u64, u64, u64, u64, u64) {`
- L50: `fn parse_cpu_ticks() -> (Vec<[u32; 4]>, [u32; 4]) {`
- L90: `pub unsafe extern "C" fn mach_host_info(`
- L137: `pub unsafe extern "C" fn mach_host_statistics64(`
- L191: `pub unsafe extern "C" fn mach_host_statistics(`
- L204: `pub unsafe extern "C" fn mach_host_processor_info(`
- L248: `pub unsafe extern "C" fn darwin_proc_pidpath(`
- L279: `pub unsafe extern "C" fn darwin_proc_pid_rusage(`
- L319: `fn host_stats_read_real_linux_memory_and_cpu() {`
- L349: `fn proc_pidpath_returns_current_exe() {`

### `crates/mach/src/lib.rs` (31 functions)

- L73: `fn semaphores() -> &'static Mutex<HashMap<MachPortT, &'static MachSemaphoreState>> {`
- L78: `fn ports() -> &'static Mutex<HashMap<MachPortT, u32>> {`
- L89: `pub extern "C" fn mach_task_self() -> MachPortT {`
- L94: `pub extern "C" fn mach_host_self() -> MachPortT {`
- L99: `pub extern "C" fn mach_thread_self() -> MachPortT {`
- L109: `pub unsafe extern "C" fn mach_port_allocate(`
- L127: `pub extern "C" fn mach_port_deallocate(_task: MachPortT, name: MachPortT) -> KernReturnT {`
- L140: `pub extern "C" fn mach_port_mod_refs(`
- L162: `pub unsafe extern "C" fn mach_timebase_info(info: *mut MachTimebaseInfo) -> KernReturnT {`
- L175: `pub extern "C" fn mach_absolute_time() -> u64 {`
- L180: `pub extern "C" fn mach_continuous_time() -> u64 {`
- L184: `fn monotonic_nanos(clk: libc::clockid_t) -> u64 {`
- L203: `pub unsafe extern "C" fn mach_vm_allocate(`
- L247: `pub extern "C" fn mach_vm_deallocate(`
- L265: `pub extern "C" fn mach_vm_protect(`
- L298: `pub unsafe extern "C" fn mach_semaphore_create(`
- L321: `pub extern "C" fn mach_semaphore_destroy(_task: MachPortT, semaphore: MachPortT) -> KernReturnT {`
- L331: `pub extern "C" fn mach_semaphore_signal(semaphore: MachPortT) -> KernReturnT {`
- L350: `pub extern "C" fn mach_semaphore_wait(semaphore: MachPortT) -> KernReturnT {`
- L374: `pub extern "C" fn mach_semaphore_timedwait(`
- L409: `pub extern "C" fn mach_thread_suspend(_target_act: MachPortT) -> KernReturnT {`
- L413: `pub extern "C" fn mach_thread_resume(_target_act: MachPortT) -> KernReturnT {`
- L419: `pub unsafe extern "C" fn mach_task_threads(`
- L442: `pub unsafe extern "C" fn mach_thread_info(`
- L463: `pub unsafe extern "C" fn mach_task_info(`
- L499: `pub unsafe extern "C" fn mach_vm_map(`
- L548: `pub extern "C" fn mach_error_string(err: KernReturnT) -> *const std::ffi::c_char {`
- L566: `pub fn resolve_mach_symbol(symbol_name: &str) -> Option<usize> {`
- L614: `fn timebase_and_monotonic_time_work() {`
- L626: `fn vm_allocate_protect_and_deallocate_work() {`
- L645: `fn semaphore_signal_and_timedwait_work() {`

## `macho`

### `crates/macho/src/code_sign.rs` (2 functions)

- L16: `fn read_be_u32(data: &[u8], offset: usize) -> Option<u32> {`
- L25: `pub(crate) fn parse_code_signature(`

### `crates/macho/src/parser.rs` (13 functions)

- L23: `pub fn parse_file(path: impl AsRef<Path>) -> Result<MachFile, MachOError> {`
- L36: `pub fn parse_bytes(bytes: &[u8]) -> Result<MachFile, MachOError> {`
- L51: `fn parse_fat(bytes: &[u8], magic: u32) -> Result<FatBinary, MachOError> {`
- L142: `fn parse_single_macho(bytes: &[u8]) -> Result<MachOImage, MachOError> {`
- L234: `fn build_header(macho: &MachO<'_>) -> MachOHeader {`
- L268: `fn extract_segments(bytes: &[u8], macho: &MachO<'_>) -> Result<Vec<SegmentInfo>, MachOError> {`
- L328: `fn extract_load_commands(`
- L603: `fn push_dylib(`
- L626: `fn read_lc_str(bytes: &[u8], cmd_offset: usize, cmdsize: usize, str_offset: u32) -> Option<String> {`
- L634: `fn extract_symbols(macho: &MachO<'_>) -> (Vec<SymbolInfo>, Option<String>) {`
- L665: `fn format_uuid(uuid: &[u8; 16]) -> String {`
- L676: `fn format_packed_version(ver: u32) -> String {`
- L683: `fn platform_to_str(platform: u32) -> String {`

### `crates/macho/src/types.rs` (4 functions)

- L90: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- L106: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- L156: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- L242: `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`

## `metal`

### `crates/metal/src/corevideo.rs` (19 functions)

- L35: `fn monotonic_nanos() -> u64 {`
- L48: `fn new(nanos: u64, period: u64) -> Self {`
- L116: `fn new() -> Self {`
- L131: `fn drop(&mut self) {`
- L143: `unsafe fn link_mut<'a>(dl_ptr: *mut c_void) -> Option<&'a mut DisplayLink> {`
- L155: `pub unsafe extern "C" fn cv_display_link_create_with_active_cg_displays(`
- L171: `pub unsafe extern "C" fn cv_display_link_create_with_cg_display(`
- L185: `pub extern "C" fn cv_display_link_set_output_callback(`
- L198: `pub extern "C" fn cv_display_link_set_output_handler(`
- L221: `pub extern "C" fn cv_display_link_start(dl_ptr: *mut c_void) -> i32 {`
- L292: `pub extern "C" fn cv_display_link_stop(dl_ptr: *mut c_void) -> i32 {`
- L303: `pub extern "C" fn cv_display_link_is_running(dl_ptr: *mut c_void) -> u8 {`
- L310: `pub extern "C" fn cv_display_link_release(dl_ptr: *mut c_void) {`
- L318: `pub extern "C" fn cv_display_link_get_nominal_refresh(dl_ptr: *mut c_void) -> CvTime {`
- L329: `pub extern "C" fn cv_display_link_set_current_cg_display(dl_ptr: *mut c_void, display: u32) -> i32 {`
- L339: `pub extern "C" fn cv_display_link_get_current_time(`
- L355: `pub(crate) fn resolve_corevideo_symbol(name: &str) -> Option<usize> {`
- L386: `pub extern "C" fn cv_display_link_get_actual_refresh(_dl: *mut c_void) -> f64 {`
- L391: `fn _keep_ptr(_: *const c_void) {`

### `crates/metal/src/descriptors.rs` (105 functions)

- L34: `fn default() -> Self {`
- L81: `fn ensure_vertex_descriptor(this: Id) -> VertexDescriptorState {`
- L99: `pub(crate) fn snapshot_vertex_descriptor(`
- L130: `pub(crate) fn vertex_layout0_stride(descriptor: Id) -> usize {`
- L157: `fn default() -> Self {`
- L186: `fn default() -> Self {`
- L203: `fn ensure_pipeline_descriptor(this: Id) -> PipelineDescriptorState {`
- L238: `fn default() -> Self {`
- L268: `fn default() -> Self {`
- L282: `fn ensure_pass_descriptor(this: Id) -> PassDescriptorState {`
- L314: `pub(crate) fn snapshot_pass(desc: Id) -> PassSnapshot {`
- L366: `extern "C" fn tex_desc_new(this: Id, _cmd: Sel) -> Id {`
- L399: `extern "C" fn td_label(this: Id, _cmd: Sel) -> Id {`
- L403: `extern "C" fn td_set_label(this: Id, _cmd: Sel, label: Id) {`
- L408: `extern "C" fn vertex_descriptor_layouts(this: Id, _cmd: Sel) -> Id {`
- L423: `extern "C" fn vertex_descriptor_set_layouts(this: Id, _cmd: Sel, _array: Id) {`
- L427: `extern "C" fn vertex_descriptor_attributes(this: Id, _cmd: Sel) -> Id {`
- L446: `extern "C" fn vertex_descriptor_set_attributes(this: Id, _cmd: Sel, _array: Id) {`
- L450: `extern "C" fn vertex_layout_stride(this: Id, _cmd: Sel) -> usize {`
- L453: `extern "C" fn vertex_layout_set_stride(this: Id, _cmd: Sel, stride: usize) {`
- L456: `extern "C" fn vertex_layout_step_function(this: Id, _cmd: Sel) -> usize {`
- L459: `extern "C" fn vertex_layout_set_step_function(this: Id, _cmd: Sel, f: usize) {`
- L462: `extern "C" fn vertex_layout_step_rate(this: Id, _cmd: Sel) -> usize {`
- L465: `extern "C" fn vertex_layout_set_step_rate(this: Id, _cmd: Sel, r: usize) {`
- L469: `extern "C" fn vertex_attribute_format(this: Id, _cmd: Sel) -> usize {`
- L472: `extern "C" fn vertex_attribute_set_format(this: Id, _cmd: Sel, f: usize) {`
- L475: `extern "C" fn vertex_attribute_offset(this: Id, _cmd: Sel) -> usize {`
- L478: `extern "C" fn vertex_attribute_set_offset(this: Id, _cmd: Sel, o: usize) {`
- L481: `extern "C" fn vertex_attribute_buffer_index(this: Id, _cmd: Sel) -> usize {`
- L484: `extern "C" fn vertex_attribute_set_buffer_index(this: Id, _cmd: Sel, i: usize) {`
- L490: `extern "C" fn rp_descriptor_new(this: Id, _cmd: Sel) -> Id {`
- L495: `extern "C" fn rp_descriptor_color_attachments(this: Id, _cmd: Sel) -> Id {`
- L514: `extern "C" fn rp_descriptor_vertex_function(this: Id, _cmd: Sel) -> Id {`
- L518: `extern "C" fn rp_descriptor_set_vertex_function(this: Id, _cmd: Sel, func: Id) {`
- L522: `extern "C" fn rp_descriptor_fragment_function(this: Id, _cmd: Sel) -> Id {`
- L526: `extern "C" fn rp_descriptor_set_fragment_function(this: Id, _cmd: Sel, func: Id) {`
- L530: `extern "C" fn rp_descriptor_set_vertex_descriptor(this: Id, _cmd: Sel, vd: Id) {`
- L534: `extern "C" fn rp_descriptor_set_depth_format(this: Id, _cmd: Sel, fmt: usize) {`
- L538: `extern "C" fn rp_descriptor_set_stencil_format(this: Id, _cmd: Sel, fmt: usize) {`
- L542: `extern "C" fn rp_descriptor_stencil_format(this: Id, _cmd: Sel) -> usize {`
- L546: `extern "C" fn rp_descriptor_sample_count(this: Id, _cmd: Sel) -> usize {`
- L550: `extern "C" fn rp_descriptor_set_sample_count(this: Id, _cmd: Sel, count: usize) {`
- L554: `extern "C" fn rp_descriptor_set_alpha_to_coverage(this: Id, _cmd: Sel, enabled: bool) {`
- L558: `extern "C" fn rp_descriptor_set_label(this: Id, _cmd: Sel, label: Id) {`
- L563: `extern "C" fn rp_descriptor_label(this: Id, _cmd: Sel) -> Id {`
- L568: `extern "C" fn rp_attachment_pixel_format(this: Id, _cmd: Sel) -> usize {`
- L571: `extern "C" fn rp_attachment_set_pixel_format(this: Id, _cmd: Sel, fmt: usize) {`
- L574: `extern "C" fn rp_attachment_blending_enabled(this: Id, _cmd: Sel) -> bool {`
- L577: `extern "C" fn rp_attachment_set_blending_enabled(this: Id, _cmd: Sel, v: bool) {`
- L580: `extern "C" fn rp_attachment_source_rgb(this: Id, _cmd: Sel) -> usize {`
- L583: `extern "C" fn rp_attachment_dest_rgb(this: Id, _cmd: Sel) -> usize {`
- L586: `extern "C" fn rp_attachment_source_alpha(this: Id, _cmd: Sel) -> usize {`
- L589: `extern "C" fn rp_attachment_dest_alpha(this: Id, _cmd: Sel) -> usize {`
- L592: `extern "C" fn rp_attachment_blend_op(_this: Id, _cmd: Sel) -> usize {`
- L595: `extern "C" fn rp_attachment_set_source_rgb(this: Id, _cmd: Sel, v: usize) {`
- L598: `extern "C" fn rp_attachment_set_dest_rgb(this: Id, _cmd: Sel, v: usize) {`
- L601: `extern "C" fn rp_attachment_set_source_alpha(this: Id, _cmd: Sel, v: usize) {`
- L604: `extern "C" fn rp_attachment_set_dest_alpha(this: Id, _cmd: Sel, v: usize) {`
- L607: `extern "C" fn rp_attachment_set_write_mask(this: Id, _cmd: Sel, v: usize) {`
- L610: `extern "C" fn rp_attachment_set_rgb_op(_this: Id, _cmd: Sel, _v: usize) {}`
- L611: `extern "C" fn rp_attachment_set_alpha_op(_this: Id, _cmd: Sel, _v: usize) {}`
- L615: `extern "C" fn pass_new(this: Id, _cmd: Sel) -> Id {`
- L620: `extern "C" fn pass_color_attachments(this: Id, _cmd: Sel) -> Id {`
- L639: `extern "C" fn pass_set_color_attachments(_this: Id, _cmd: Sel, _array: Id) {}`
- L641: `extern "C" fn pass_depth_attachment(this: Id, _cmd: Sel) -> Id {`
- L652: `extern "C" fn pass_stencil_attachment(this: Id, _cmd: Sel) -> Id {`
- L663: `extern "C" fn pass_set_depth_attachment(this: Id, _cmd: Sel, att: Id) {`
- L667: `extern "C" fn pass_set_stencil_attachment(this: Id, _cmd: Sel, att: Id) {`
- L671: `extern "C" fn pass_render_target_width(this: Id, _cmd: Sel) -> usize {`
- L675: `extern "C" fn pass_render_target_height(this: Id, _cmd: Sel) -> usize {`
- L679: `extern "C" fn pass_set_render_target_width(this: Id, _cmd: Sel, w: usize) {`
- L683: `extern "C" fn pass_set_render_target_height(this: Id, _cmd: Sel, h: usize) {`
- L687: `extern "C" fn pass_set_render_target_array_length(this: Id, _cmd: Sel, l: usize) {`
- L694: `extern "C" fn att_texture(this: Id, _cmd: Sel) -> Id {`
- L697: `extern "C" fn att_set_texture(this: Id, _cmd: Sel, texture: Id) {`
- L700: `extern "C" fn att_level(this: Id, _cmd: Sel) -> usize {`
- L703: `extern "C" fn att_set_level(this: Id, _cmd: Sel, v: usize) {`
- L706: `extern "C" fn att_slice(this: Id, _cmd: Sel) -> usize {`
- L709: `extern "C" fn att_resolve_texture(this: Id, _cmd: Sel) -> Id {`
- L712: `extern "C" fn att_set_resolve_texture(this: Id, _cmd: Sel, tex: Id) {`
- L715: `extern "C" fn att_resolve_level(this: Id, _cmd: Sel) -> usize {`
- L718: `extern "C" fn att_set_resolve_level(this: Id, _cmd: Sel, v: usize) {`
- L721: `extern "C" fn att_resolve_slice(this: Id, _cmd: Sel) -> usize {`
- L724: `extern "C" fn att_set_resolve_slice(this: Id, _cmd: Sel, v: usize) {`
- L727: `extern "C" fn att_resolve_depth_plane(this: Id, _cmd: Sel) -> usize {`
- L730: `extern "C" fn att_set_resolve_depth_plane(this: Id, _cmd: Sel, v: usize) {`
- L733: `extern "C" fn att_set_slice(this: Id, _cmd: Sel, v: usize) {`
- L736: `extern "C" fn att_load_action(this: Id, _cmd: Sel) -> usize {`
- L739: `extern "C" fn att_set_load_action(this: Id, _cmd: Sel, v: usize) {`
- L742: `extern "C" fn att_store_action(this: Id, _cmd: Sel) -> usize {`
- L745: `extern "C" fn att_set_store_action(this: Id, _cmd: Sel, v: usize) {`
- L748: `extern "C" fn att_clear_color(this: Id, _cmd: Sel) -> MTLClearColor {`
- L751: `extern "C" fn att_set_clear_color(this: Id, _cmd: Sel, color: MTLClearColor) {`
- L754: `extern "C" fn att_clear_depth(this: Id, _cmd: Sel) -> f64 {`
- L757: `extern "C" fn att_set_clear_depth(this: Id, _cmd: Sel, v: f64) {`
- L760: `extern "C" fn att_set_clear_stencil(_this: Id, _cmd: Sel, _v: u32) {}`
- L763: `pub(crate) fn register_descriptor_classes() {`
- L1135: `extern "C" fn co_noop(_this: Id, _cmd: Sel, _arg: usize) {}`
- L1136: `extern "C" fn co_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}`
- L1137: `extern "C" fn co_zero(_this: Id, _cmd: Sel) -> usize {`
- L1140: `extern "C" fn co_true(_this: Id, _cmd: Sel) -> bool {`
- L1192: `extern "C" fn tex_desc_2d_factory(`
- L1214: `extern "C" fn vertex_descriptor_factory(cls: Id, _cmd: Sel) -> Id {`
- L1220: `extern "C" fn pass_factory(cls: Id, _cmd: Sel) -> Id {`
- L1228: `fn _assert_imports(_: *const c_void) {}`

### `crates/metal/src/encoder.rs` (76 functions)

- L51: `fn default() -> Self {`
- L170: `fn clear_targets(pass: &PassSnapshot) {`
- L181: `fn fetch_vertex_points(`
- L272: `fn fragment_color(draw: &DrawRecord) -> [u8; 4] {`
- L325: `fn sample_bilinear(src: &Image, u: f64, v: f64) -> [u8; 4] {`
- L352: `fn draw_textured_bbox(`
- L408: `fn resolve_vertex_source(draw: &DrawRecord, buffer_index: usize) -> Option<(Vec<u8>, usize)> {`
- L426: `fn read_f32_le(bytes: &[u8], off: usize) -> Option<f32> {`
- L431: `fn read_attr_vec4(bytes: &[u8], off: usize, format: usize) -> Option<[f32; 4]> {`
- L534: `fn read_f16_le(bytes: &[u8], off: usize) -> Option<f32> {`
- L541: `fn read_half4_le(bytes: &[u8], off: usize) -> Option<[f32; 4]> {`
- L550: `fn read_mat3x3_xy(bytes: &[u8], off: usize) -> Option<[f32; 6]> {`
- L562: `fn read_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {`
- L567: `fn read_vertex_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {`
- L587: `fn read_fragment_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {`
- L607: `fn collect_draw_indices(draw: &DrawRecord) -> Vec<usize> {`
- L637: `fn fetch_shader_vertices(`
- L767: `fn execute_draw(target: usize, draw: &DrawRecord) {`
- L1010: `fn execute_blit(op: &BlitOp) {`
- L1121: `pub(crate) fn commit_command_buffer(cb: Id) {`
- L1215: `extern "C" fn command_queue_new(_this: Id, _cmd: Sel) -> Id {`
- L1220: `extern "C" fn command_queue_command_buffer(_this: Id, _cmd: Sel) -> Id {`
- L1225: `extern "C" fn command_queue_device(_this: Id, _cmd: Sel) -> Id {`
- L1229: `extern "C" fn command_queue_set_label(this: Id, _cmd: Sel, label: Id) {`
- L1234: `extern "C" fn command_queue_label(this: Id, _cmd: Sel) -> Id {`
- L1241: `pub(crate) fn create_command_buffer(device: usize) -> Id {`
- L1255: `extern "C" fn cb_set_label(this: Id, _cmd: Sel, label: Id) {`
- L1259: `extern "C" fn cb_label(this: Id, _cmd: Sel) -> Id {`
- L1264: `extern "C" fn cb_enqueue(this: Id, _cmd: Sel) {`
- L1267: `extern "C" fn cb_commit(this: Id, _cmd: Sel) {`
- L1293: `extern "C" fn cb_wait_until_completed(this: Id, _cmd: Sel) {`
- L1296: `extern "C" fn cb_wait_until_scheduled(this: Id, _cmd: Sel) {`
- L1299: `extern "C" fn cb_status(this: Id, _cmd: Sel) -> usize {`
- L1302: `extern "C" fn cb_error(_this: Id, _cmd: Sel) -> Id {`
- L1305: `extern "C" fn cb_device(this: Id, _cmd: Sel) -> Id {`
- L1314: `extern "C" fn cb_add_completed_handler(this: Id, _cmd: Sel, block: *mut c_void) {`
- L1344: `extern "C" fn cb_render_encoder(this: Id, _cmd: Sel, descriptor: Id) -> Id {`
- L1372: `extern "C" fn cb_blit_encoder(this: Id, _cmd: Sel) -> Id {`
- L1383: `extern "C" fn cb_compute_encoder(this: Id, _cmd: Sel) -> Id {`
- L1388: `extern "C" fn cb_present_drawable(this: Id, _cmd: Sel, drawable: Id) {`
- L1400: `extern "C" fn cb_present_drawable_at_time(this: Id, _cmd: Sel, drawable: Id, _t: f64) {`
- L1406: `extern "C" fn enc_end_encoding(this: Id, _cmd: Sel) {`
- L1418: `extern "C" fn enc_set_pipeline(this: Id, _cmd: Sel, state: Id) {`
- L1421: `extern "C" fn enc_set_viewport(this: Id, _cmd: Sel, viewport: MTLViewport) {`
- L1424: `extern "C" fn enc_set_scissor(this: Id, _cmd: Sel, rect: MTLScissorRect) {`
- L1427: `extern "C" fn enc_set_vertex_buffer(this: Id, _cmd: Sel, buffer: Id, offset: usize, index: usize) {`
- L1435: `extern "C" fn enc_set_vertex_buffer_offset(this: Id, _cmd: Sel, offset: usize, index: usize) {`
- L1447: `extern "C" fn enc_set_fragment_buffer(`
- L1461: `extern "C" fn enc_set_fragment_buffer_offset(this: Id, _cmd: Sel, offset: usize, index: usize) {`
- L1473: `extern "C" fn enc_set_vertex_buffers(`
- L1497: `extern "C" fn enc_set_fragment_buffers(`
- L1523: `extern "C" fn enc_set_vertex_bytes(`
- L1539: `extern "C" fn enc_set_fragment_bytes(`
- L1555: `extern "C" fn enc_set_fragment_texture(this: Id, _cmd: Sel, texture: Id, _index: usize) {`
- L1558: `extern "C" fn enc_set_fragment_textures(this: Id, _cmd: Sel, textures: *const Id, range: NSRange) {`
- L1573: `extern "C" fn enc_set_vertex_texture(_this: Id, _cmd: Sel, _texture: Id, _index: usize) {}`
- L1574: `extern "C" fn enc_set_blend_color(this: Id, _cmd: Sel, r: f32, g: f32, b: f32, a: f32) {`
- L1577: `extern "C" fn enc_noop(_this: Id, _cmd: Sel) {}`
- L1578: `extern "C" fn enc_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L1579: `extern "C" fn enc_noop_uint(_this: Id, _cmd: Sel, _arg: usize) {}`
- L1581: `extern "C" fn enc_draw_primitives(`
- L1608: `extern "C" fn enc_draw_primitives_instanced(`
- L1618: `extern "C" fn enc_draw_primitives_instanced_base(`
- L1629: `extern "C" fn enc_draw_indexed(`
- L1664: `extern "C" fn enc_draw_indexed_instanced(`
- L1684: `extern "C" fn enc_draw_indexed_instanced_base(`
- L1709: `extern "C" fn blit_end_encoding(this: Id, _cmd: Sel) {`
- L1712: `extern "C" fn blit_copy_texture_to_texture(`
- L1742: `extern "C" fn blit_copy_buffer_to_buffer(`
- L1765: `extern "C" fn blit_copy_texture_to_buffer(`
- L1793: `extern "C" fn blit_copy_buffer_to_texture(`
- L1824: `extern "C" fn blit_fill_buffer(this: Id, _cmd: Sel, buffer: Id, range: NSRange, value: u8) {`
- L1837: `extern "C" fn blit_noop(_this: Id, _cmd: Sel) {}`
- L1847: `pub(crate) fn register_encoder_classes() {`
- L2044: `extern "C" fn blit_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L2045: `extern "C" fn blit_noop_uint(_this: Id, _cmd: Sel, _a: usize, _b: usize) {}`

### `crates/metal/src/image.rs` (20 functions)

- L25: `pub fn new(width: usize, height: usize, pixel_format: usize) -> Self {`
- L36: `pub fn clear(&mut self, rgba: [u8; 4]) {`
- L44: `pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {`
- L58: `pub fn blend_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {`
- L84: `pub fn replace_region(`
- L136: `pub fn get_region(`
- L182: `pub fn new(width: usize, height: usize, fill: [u8; 4]) -> Self {`
- L193: `pub fn from_rgba(width: usize, height: usize, rgba: Vec<u8>) -> Self {`
- L202: `pub fn from_image(image: &Image) -> Self {`
- L230: `pub fn bytes_per_pixel(pixel_format: usize) -> usize {`
- L241: `pub fn decode_pixel(pixel_format: usize, src: &[u8]) -> [u8; 4] {`
- L277: `pub fn encode_pixel(pixel_format: usize, rgba: [u8; 4], dst: &mut [u8]) {`
- L315: `pub fn f16_to_f32(bits: u16) -> f32 {`
- L334: `pub fn f32_to_f16(value: f32) -> u16 {`
- L360: `pub(crate) unsafe fn bytes_from_ptr<'a>(ptr: *const c_void, len: usize) -> &'a [u8] {`
- L374: `fn bgra_replace_region_converts_to_canonical_rgba() {`
- L384: `fn get_region_round_trips_bgra() {`
- L394: `fn replace_region_rejects_truncated_input() {`
- L400: `fn replace_region_allows_tightly_packed_last_row() {`
- L412: `fn half_float_round_trip() {`

### `crates/metal/src/layer.rs` (53 functions)

- L44: `fn default() -> Self {`
- L65: `fn resolved_drawable_size(&self) -> CGSize {`
- L102: `pub fn take_presented_frame() -> Option<PresentedFrame> {`
- L112: `pub fn take_presented_frame_if_newer(last_gen: &mut u64) -> Option<PresentedFrame> {`
- L126: `pub fn publish_frame(frame: PresentedFrame) {`
- L132: `pub fn present_drawable(drawable: Id) {`
- L154: `pub fn present_layer(layer: Id) {`
- L159: `pub fn set_buffer_bytes(buffer: Id, bytes: Vec<u8>) {`
- L165: `pub fn set_texture_frame(texture: Id, frame: PresentedFrame) {`
- L178: `pub fn buffer_bytes_snapshot(buffer: Id) -> Option<Vec<u8>> {`
- L184: `fn layer_defaults(this: Id) -> LayerState {`
- L193: `extern "C" fn layer_class_layer(cls: Id, _cmd: Sel) -> Id {`
- L203: `extern "C" fn layer_new(cls: Id, _cmd: Sel) -> Id {`
- L207: `extern "C" fn layer_init(this: Id, _cmd: Sel) -> Id {`
- L218: `extern "C" fn layer_device(this: Id, _cmd: Sel) -> Id {`
- L222: `extern "C" fn layer_set_device(this: Id, _cmd: Sel, device: Id) {`
- L226: `extern "C" fn layer_pixel_format(this: Id, _cmd: Sel) -> usize {`
- L229: `extern "C" fn layer_set_pixel_format(this: Id, _cmd: Sel, format: usize) {`
- L233: `extern "C" fn layer_drawable_size(this: Id, _cmd: Sel) -> CGSize {`
- L236: `extern "C" fn layer_set_drawable_size(this: Id, _cmd: Sel, size: CGSize) {`
- L240: `extern "C" fn layer_contents_scale(this: Id, _cmd: Sel) -> f64 {`
- L243: `extern "C" fn layer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {`
- L253: `extern "C" fn layer_bounds(this: Id, _cmd: Sel) -> CGRect {`
- L256: `extern "C" fn layer_set_bounds(this: Id, _cmd: Sel, rect: CGRect) {`
- L260: `extern "C" fn layer_frame(this: Id, _cmd: Sel) -> CGRect {`
- L263: `extern "C" fn layer_set_frame(this: Id, _cmd: Sel, rect: CGRect) {`
- L266: `extern "C" fn layer_framebuffer_only(this: Id, _cmd: Sel) -> bool {`
- L269: `extern "C" fn layer_set_framebuffer_only(this: Id, _cmd: Sel, value: bool) {`
- L273: `extern "C" fn layer_opaque(this: Id, _cmd: Sel) -> bool {`
- L276: `extern "C" fn layer_set_opaque(this: Id, _cmd: Sel, value: bool) {`
- L280: `extern "C" fn layer_colorspace(this: Id, _cmd: Sel) -> Id {`
- L283: `extern "C" fn layer_set_colorspace(this: Id, _cmd: Sel, value: Id) {`
- L287: `extern "C" fn layer_presents_with_transaction(this: Id, _cmd: Sel) -> bool {`
- L290: `extern "C" fn layer_set_presents_with_transaction(this: Id, _cmd: Sel, value: bool) {`
- L294: `extern "C" fn layer_display_sync_enabled(this: Id, _cmd: Sel) -> bool {`
- L297: `extern "C" fn layer_set_display_sync_enabled(this: Id, _cmd: Sel, value: bool) {`
- L301: `extern "C" fn layer_maximum_drawables(this: Id, _cmd: Sel) -> usize {`
- L304: `extern "C" fn layer_set_maximum_drawables(this: Id, _cmd: Sel, count: usize) {`
- L308: `extern "C" fn layer_label(this: Id, _cmd: Sel) -> Id {`
- L312: `extern "C" fn layer_set_label(this: Id, _cmd: Sel, label: Id) {`
- L318: `extern "C" fn layer_noop(_this: Id, _cmd: Sel) {}`
- L319: `extern "C" fn layer_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}`
- L320: `extern "C" fn layer_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}`
- L321: `extern "C" fn layer_noop_uint(_this: Id, _cmd: Sel, _arg: usize) {}`
- L322: `extern "C" fn layer_noop_float(_this: Id, _cmd: Sel, _arg: f64) {}`
- L324: `extern "C" fn layer_next_drawable(this: Id, _cmd: Sel) -> Id {`
- L373: `extern "C" fn drawable_texture(this: Id, _cmd: Sel) -> Id {`
- L378: `extern "C" fn drawable_layer(this: Id, _cmd: Sel) -> Id {`
- L383: `extern "C" fn drawable_id(this: Id, _cmd: Sel) -> u64 {`
- L386: `extern "C" fn drawable_present(this: Id, _cmd: Sel) {`
- L391: `pub(crate) fn register_layer_classes() {`
- L528: `fn drawable_size_follows_bounds_and_contents_scale() {`
- L552: `fn next_drawable_uses_the_layer_format() {`

### `crates/metal/src/lib.rs` (48 functions)

- L80: `fn const_table() -> &'static Mutex<HashMap<&'static str, usize>> {`
- L88: `pub(crate) fn class_named(name: &str) -> *mut ObjcClass {`
- L95: `pub(crate) fn alloc_instance_of(name: &str) -> Id {`
- L100: `pub(crate) fn cfstring_ref(text: &str) -> Id {`
- L105: `pub(crate) fn cfstring_to_string(obj: Id) -> String {`
- L114: `extern "C" fn device_name(_this: Id, _cmd: Sel) -> Id {`
- L119: `extern "C" fn device_max_threads(_this: Id, _cmd: Sel) -> types::MTLSize {`
- L123: `extern "C" fn device_supports_family(_this: Id, _cmd: Sel, _family: isize) -> bool {`
- L127: `extern "C" fn device_supports_sample_count(_this: Id, _cmd: Sel, count: usize) -> bool {`
- L131: `extern "C" fn device_registry_id(_this: Id, _cmd: Sel) -> u64 {`
- L135: `extern "C" fn device_true(_this: Id, _cmd: Sel) -> bool {`
- L139: `extern "C" fn device_false(_this: Id, _cmd: Sel) -> bool {`
- L143: `fn create_command_queue(device: Id) -> Id {`
- L155: `extern "C" fn device_new_command_queue(this: Id, _cmd: Sel) -> Id {`
- L159: `extern "C" fn device_new_command_queue_count(this: Id, _cmd: Sel, _count: usize) -> Id {`
- L163: `extern "C" fn device_new_buffer_with_length(`
- L172: `extern "C" fn device_new_buffer_with_bytes(`
- L183: `extern "C" fn device_new_buffer_with_bytes_no_copy(`
- L194: `extern "C" fn device_new_texture_with_descriptor(_this: Id, _cmd: Sel, descriptor: Id) -> Id {`
- L211: `extern "C" fn device_new_texture_with_descriptor_options(`
- L220: `extern "C" fn device_new_texture_with_descriptor_iosurface_plane(`
- L243: `fn clear_out_error(error: *mut Id) {`
- L250: `extern "C" fn device_new_default_library(_this: Id, _cmd: Sel) -> Id {`
- L254: `extern "C" fn device_new_default_library_with_bundle(`
- L264: `extern "C" fn device_new_library_with_source(`
- L275: `extern "C" fn device_new_library_with_data(_this: Id, _cmd: Sel, _data: Id, error: *mut Id) -> Id {`
- L280: `extern "C" fn device_new_library_with_url(_this: Id, _cmd: Sel, _url: Id, error: *mut Id) -> Id {`
- L285: `extern "C" fn device_new_library_with_file(_this: Id, _cmd: Sel, _path: Id, error: *mut Id) -> Id {`
- L290: `extern "C" fn device_new_render_pipeline_state(`
- L300: `extern "C" fn device_new_render_pipeline_state_options(`
- L316: `extern "C" fn device_new_compute_pipeline_state(`
- L326: `extern "C" fn compute_pipeline_device(_this: Id, _cmd: Sel) -> Id {`
- L330: `extern "C" fn compute_pipeline_max_threads(_this: Id, _cmd: Sel) -> usize {`
- L334: `extern "C" fn compute_pipeline_execution_width(_this: Id, _cmd: Sel) -> usize {`
- L338: `extern "C" fn compute_pipeline_label(_this: Id, _cmd: Sel) -> Id {`
- L342: `extern "C" fn device_new_depth_stencil_state(_this: Id, _cmd: Sel, _descriptor: Id) -> Id {`
- L348: `extern "C" fn device_new_sampler_state(_this: Id, _cmd: Sel, _descriptor: Id) -> Id {`
- L354: `extern "C" fn device_self_id(this: Id, _cmd: Sel) -> Id {`
- L361: `pub extern "C" fn mtl_create_system_default_device() -> Id {`
- L371: `pub extern "C" fn mtl_copy_all_devices() -> CFTypeRef {`
- L380: `extern "C" fn capture_manager_shared(cls: Id, _cmd: Sel) -> Id {`
- L384: `extern "C" fn noop_void(_this: Id, _cmd: Sel) {}`
- L387: `pub(crate) extern "C" fn noop_self_return(ptr: *mut c_void) -> *mut c_void {`
- L392: `pub fn ensure_metal_initialized() {`
- L555: `pub fn resolve_metal_symbol(symbol_name: &str) -> Option<usize> {`
- L579: `fn _texture_descriptor_default() -> TextureDescriptorState {`
- L589: `fn device_and_iosurface_work() {`
- L599: `fn texture_descriptor_drives_texture_size() {`

### `crates/metal/src/pipeline.rs` (19 functions)

- L69: `fn default() -> Self {`
- L111: `fn default() -> Self {`
- L137: `fn classify_fragment_source(src: &str) -> FragmentKind {`
- L154: `fn detect_uniform_layout(vert_src: &str) -> UniformLayout {`
- L238: `pub(crate) fn function_name(func: Id) -> String {`
- L244: `pub(crate) fn create_library(source: &str) -> Id {`
- L257: `extern "C" fn library_new_function(this: Id, _cmd: Sel, name: Id) -> Id {`
- L279: `extern "C" fn library_function_names(this: Id, _cmd: Sel) -> Id {`
- L298: `extern "C" fn library_label(this: Id, _cmd: Sel) -> Id {`
- L304: `extern "C" fn library_set_label(this: Id, _cmd: Sel, label: Id) {`
- L309: `extern "C" fn function_name_getter(this: Id, _cmd: Sel) -> Id {`
- L315: `pub(crate) fn create_pipeline_state(descriptor: Id) -> Id {`
- L436: `extern "C" fn pipeline_label(this: Id, _cmd: Sel) -> Id {`
- L442: `extern "C" fn pipeline_set_label(this: Id, _cmd: Sel, label: Id) {`
- L451: `extern "C" fn sampler_label(this: Id, _cmd: Sel) -> Id {`
- L456: `extern "C" fn sampler_set_label(this: Id, _cmd: Sel, label: Id) {`
- L460: `extern "C" fn depth_label(this: Id, _cmd: Sel) -> Id {`
- L465: `extern "C" fn depth_set_label(this: Id, _cmd: Sel, label: Id) {`
- L470: `pub(crate) fn register_pipeline_classes() {`

### `crates/metal/src/raster.rs` (18 functions)

- L33: `fn new(image: &Image, scissor: Option<MTLScissorRect>) -> Self {`
- L54: `fn is_empty(&self) -> bool {`
- L59: `fn clamp_span(&self, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> Option<[usize; 4]> {`
- L75: `pub fn ndc_to_pixel(viewport: &MTLViewport, ndc_x: f64, ndc_y: f64) -> ScreenPoint {`
- L83: `fn write_pixel(image: &mut Image, x: usize, y: usize, color: [u8; 4], blend: BlendMode) {`
- L95: `pub fn fill_triangle(`
- L152: `pub fn fill_primitives(`
- L204: `pub fn stroke_line(`
- L259: `fn blend_factor(factor: usize, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {`
- L279: `pub fn blend_rgba(`
- L320: `fn sample_bilinear_f32(src: &Image, u: f32, v: f32) -> [f32; 4] {`
- L369: `pub fn fill_solid_rect(`
- L488: `pub fn fill_shaded_triangle(`
- L842: `pub fn full_viewport(image: &Image) -> MTLViewport {`
- L860: `fn fills_triangle_interior() {`
- L875: `fn scissor_clips_output() {`
- L895: `fn circle_edge_blends_translucent_interior() {`
- L939: `fn ndc_mapping_flips_y() {`

### `crates/metal/src/resources.rs` (34 functions)

- L28: `fn default() -> Self {`
- L53: `pub(crate) fn buffer_bytes(buffer: Id) -> Option<Vec<u8>> {`
- L58: `pub(crate) fn set_buffer_bytes(buffer: Id, bytes: Vec<u8>) {`
- L63: `pub(crate) fn create_texture(state: TextureState) -> Id {`
- L71: `extern "C" fn texture_width(this: Id, _cmd: Sel) -> usize {`
- L74: `extern "C" fn texture_height(this: Id, _cmd: Sel) -> usize {`
- L77: `extern "C" fn texture_depth(_this: Id, _cmd: Sel) -> usize {`
- L80: `extern "C" fn texture_pixel_format(this: Id, _cmd: Sel) -> usize {`
- L85: `extern "C" fn texture_mipmap_count(this: Id, _cmd: Sel) -> usize {`
- L88: `extern "C" fn texture_sample_count(this: Id, _cmd: Sel) -> usize {`
- L91: `extern "C" fn texture_usage(this: Id, _cmd: Sel) -> usize {`
- L94: `extern "C" fn texture_storage_mode(this: Id, _cmd: Sel) -> usize {`
- L97: `extern "C" fn texture_iosurface(this: Id, _cmd: Sel) -> Id {`
- L102: `extern "C" fn texture_label(this: Id, _cmd: Sel) -> Id {`
- L107: `extern "C" fn texture_set_label(this: Id, _cmd: Sel, label: Id) {`
- L113: `extern "C" fn texture_replace_region(`
- L149: `extern "C" fn texture_replace_region_slice(`
- L162: `extern "C" fn texture_get_bytes(`
- L191: `extern "C" fn texture_get_bytes_ex(`
- L202: `extern "C" fn texture_new_view(this: Id, _cmd: Sel, pixel_format: usize) -> Id {`
- L217: `extern "C" fn texture_is_shared(_this: Id, _cmd: Sel) -> bool {`
- L221: `extern "C" fn texture_noop(this: Id, _cmd: Sel) {`
- L227: `extern "C" fn buffer_contents(this: Id, _cmd: Sel) -> *mut c_void {`
- L231: `extern "C" fn buffer_length(this: Id, _cmd: Sel) -> usize {`
- L235: `extern "C" fn buffer_set_label(this: Id, _cmd: Sel, label: Id) {`
- L241: `extern "C" fn buffer_label(this: Id, _cmd: Sel) -> Id {`
- L247: `extern "C" fn buffer_storage_mode(this: Id, _cmd: Sel) -> usize {`
- L251: `extern "C" fn buffer_remote_storage(_this: Id, _cmd: Sel) -> Id {`
- L256: `pub(crate) fn create_buffer(length: usize, storage_mode: usize) -> Id {`
- L271: `pub(crate) fn create_buffer_with_bytes(bytes: &[u8], storage_mode: usize) -> Id {`
- L285: `pub(crate) fn register_resource_classes() {`
- L366: `extern "C" fn buffer_set_label_ignored(_this: Id, _cmd: Sel, _a: usize, _b: usize) {}`
- L374: `fn texture_round_trips_through_replace_and_get_bytes() {`
- L407: `fn buffer_contents_point_to_stable_memory() {`

### `crates/metal/src/store.rs` (10 functions)

- L31: `fn map(&self) -> &Mutex<HashMap<usize, T>> {`
- L36: `pub(crate) fn insert(&self, obj: Id, value: T) {`
- L44: `pub(crate) fn with<R>(&self, obj: Id, f: impl FnOnce(&T) -> R) -> Option<R> {`
- L53: `pub(crate) fn with_mut<R>(&self, obj: Id, f: impl FnOnce(&mut T) -> R) -> Option<R> {`
- L64: `pub(crate) fn with_or_default<R>(&self, obj: Id, f: impl FnOnce(&mut T) -> R) -> R`
- L78: `pub(crate) fn with_or_insert<R>(`
- L94: `pub(crate) fn get_cloned(&self, obj: Id) -> Option<T>`
- L102: `pub(crate) fn remove(&self, obj: Id) -> Option<T> {`
- L111: `pub(crate) fn contains(&self, obj: Id) -> bool {`
- L116: `pub(crate) fn for_each(&self, mut f: impl FnMut(usize, &mut T)) {`

### `crates/metal/src/surface.rs` (57 functions)

- L40: `fn pixel_buffer_wrants_bgra() -> u32 {`
- L46: `pub extern "C" fn iosurface_create(properties: CFTypeRef) -> *mut c_void {`
- L82: `pub fn iosurface_create_with_format(`
- L112: `pub fn iosurface_create_with_size(width: usize, height: usize, bpp: usize) -> *mut c_void {`
- L117: `pub fn publish_iosurface(surface: usize) -> bool {`
- L152: `pub(crate) fn write_image_to_surface(surface: Id, width: usize, height: usize, rgba: &[u8]) {`
- L163: `fn write_into_state(s: &mut SurfaceState, width: usize, height: usize, rgba: &[u8]) {`
- L189: `pub(crate) fn iosurface_get_width_for_test(surface: *const c_void) -> usize {`
- L194: `pub(crate) fn iosurface_get_height_for_test(surface: *const c_void) -> usize {`
- L199: `pub(crate) fn iosurface_base_for_test(surface: *mut c_void) -> Option<*mut c_void> {`
- L208: `extern "C" fn iosurface_get_width(surface: *const c_void) -> usize {`
- L214: `extern "C" fn iosurface_get_height(surface: *const c_void) -> usize {`
- L220: `extern "C" fn iosurface_get_bytes_per_row(surface: *const c_void) -> usize {`
- L226: `extern "C" fn iosurface_get_bytes_per_element(surface: *const c_void) -> usize {`
- L232: `extern "C" fn iosurface_get_base_address(surface: *mut c_void) -> *mut c_void {`
- L240: `extern "C" fn iosurface_get_id(surface: *const c_void) -> u32 {`
- L246: `extern "C" fn iosurface_get_pixel_format(surface: *const c_void) -> u32 {`
- L255: `extern "C" fn iosurface_get_alloc_size(surface: *const c_void) -> usize {`
- L261: `extern "C" fn iosurface_get_property_maximum(_property: *const c_void) -> usize {`
- L264: `extern "C" fn iosurface_get_width_of_plane(surface: *const c_void, _plane: usize) -> usize {`
- L267: `extern "C" fn iosurface_get_height_of_plane(surface: *const c_void, _plane: usize) -> usize {`
- L270: `extern "C" fn iosurface_get_bytes_per_row_of_plane(surface: *const c_void, _plane: usize) -> usize {`
- L273: `extern "C" fn iosurface_get_base_address_of_plane(`
- L279: `extern "C" fn iosurface_get_plane_count(_surface: *const c_void) -> usize {`
- L282: `extern "C" fn iosurface_get_seed(surface: *const c_void) -> u32 {`
- L285: `extern "C" fn iosurface_lock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> i32 {`
- L288: `extern "C" fn iosurface_unlock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> i32 {`
- L291: `extern "C" fn iosurface_align_property(_prop: *const c_void, value: usize) -> usize {`
- L294: `extern "C" fn iosurface_is_in_use(_surface: *const c_void) -> bool {`
- L297: `extern "C" fn iosurface_set_value(_surface: *mut c_void, _key: *const c_void, _val: *const c_void) {`
- L299: `extern "C" fn iosurface_set_name(_surface: *mut c_void, _name: *const c_void) {}`
- L300: `extern "C" fn iosurface_increment_use_count(_surface: *mut c_void) {}`
- L301: `extern "C" fn iosurface_decrement_use_count(_surface: *mut c_void) {}`
- L305: `pub fn live_surface_count() -> usize {`
- L314: `pub extern "C" fn cv_pixel_buffer_create(`
- L348: `extern "C" fn cv_pixel_buffer_create_with_bytes(`
- L400: `extern "C" fn cv_pixel_buffer_create_with_io_surface(`
- L422: `pub extern "C" fn cv_pixel_buffer_release(buf: *mut c_void) {`
- L428: `extern "C" fn cv_pixel_buffer_get_width(pb: *const c_void) -> usize {`
- L431: `extern "C" fn cv_pixel_buffer_get_height(pb: *const c_void) -> usize {`
- L434: `extern "C" fn cv_pixel_buffer_get_width_of_plane(pb: *const c_void, _plane: usize) -> usize {`
- L437: `extern "C" fn cv_pixel_buffer_get_height_of_plane(pb: *const c_void, _plane: usize) -> usize {`
- L440: `extern "C" fn cv_pixel_buffer_get_pixel_format_type(pb: *const c_void) -> u32 {`
- L446: `extern "C" fn cv_pixel_buffer_get_bytes_per_row(pb: *const c_void) -> usize {`
- L451: `extern "C" fn cv_pixel_buffer_get_base_address(pb: *mut c_void) -> *mut c_void {`
- L456: `extern "C" fn cv_pixel_buffer_lock_base_address(pb: *mut c_void, _flags: u64) -> i32 {`
- L462: `extern "C" fn cv_pixel_buffer_unlock_base_address(pb: *mut c_void, _flags: u64) -> i32 {`
- L468: `extern "C" fn cv_pixel_buffer_get_io_surface(pb: *mut c_void) -> *mut c_void {`
- L471: `extern "C" fn cv_get_host_clock_frequency() -> f64 {`
- L477: `pub extern "C" fn cv_metal_texture_cache_create(`
- L493: `pub extern "C" fn cv_metal_texture_cache_create_texture_from_image(`
- L544: `pub extern "C" fn cv_metal_texture_cache_flush(_cache: *mut c_void, _options: u64) {}`
- L546: `pub extern "C" fn cv_metal_texture_get_texture(cv_texture: *const c_void) -> *mut c_void {`
- L552: `extern "C" fn cv_metal_texture_is_flipped(_cv_texture: *const c_void) -> u8 {`
- L556: `extern "C" fn cv_metal_texture_get_clean_tex_coords(`
- L581: `pub(crate) fn resolve_surface_symbol(name: &str) -> Option<usize> {`
- L651: `fn _unused(_: MTLRegion) {}`

### `crates/metal/src/types.rs` (3 functions)

- L94: `fn default() -> Self {`
- L125: `fn default() -> Self {`
- L138: `pub fn to_rgba8(self) -> [u8; 4] {`

## `networking`

### `crates/networking/src/lib.rs` (43 functions)

- L80: `fn kqueue_state() -> &'static std::sync::Mutex<KqueueState> {`
- L118: `pub fn darwin_af_to_linux(family: c_int) -> c_int {`
- L129: `pub fn linux_af_to_darwin(family: c_int) -> c_int {`
- L143: `pub unsafe fn darwin_to_linux_sockaddr(`
- L203: `pub unsafe fn linux_to_darwin_sockaddr(`
- L244: `pub extern "C" fn darwin_socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int {`
- L262: `pub unsafe extern "C" fn darwin_socketpair(`
- L295: `pub unsafe extern "C" fn darwin_bind(`
- L316: `pub unsafe extern "C" fn darwin_connect(`
- L334: `pub extern "C" fn darwin_listen(sockfd: c_int, backlog: c_int) -> c_int {`
- L347: `pub unsafe extern "C" fn darwin_accept(`
- L382: `pub unsafe extern "C" fn darwin_send(`
- L403: `pub unsafe extern "C" fn darwin_recv(`
- L422: `pub extern "C" fn darwin_shutdown(sockfd: c_int, how: c_int) -> c_int {`
- L434: `pub unsafe extern "C" fn darwin_sendto(`
- L478: `pub unsafe extern "C" fn darwin_recvfrom(`
- L522: `pub unsafe extern "C" fn darwin_getsockname(`
- L543: `pub unsafe extern "C" fn darwin_getpeername(`
- L560: `fn translate_sockopt(level: c_int, optname: c_int) -> Option<(c_int, c_int)> {`
- L624: `pub unsafe extern "C" fn darwin_setsockopt(`
- L657: `pub unsafe extern "C" fn darwin_getsockopt(`
- L678: `fn inet_pton(af: c_int, src: *const c_char, dst: *mut c_void) -> c_int;`
- L679: `fn inet_ntop(`
- L691: `pub unsafe extern "C" fn darwin_inet_pton(`
- L704: `pub unsafe extern "C" fn darwin_inet_ntop(`
- L718: `pub unsafe extern "C" fn darwin_getaddrinfo(`
- L832: `pub unsafe extern "C" fn darwin_freeaddrinfo(mut ai: *mut DarwinAddrInfo) {`
- L849: `pub extern "C" fn darwin_kqueue() -> c_int {`
- L862: `pub unsafe extern "C" fn darwin_kevent(`
- L1239: `pub extern "C" fn darwin_sc_network_reachability_create(`
- L1248: `pub unsafe extern "C" fn darwin_sc_network_reachability_get_flags(`
- L1281: `pub extern "C" fn darwin_sc_network_reachability_noop() -> u8 {`
- L1297: `unsafe fn host_sockaddr_to_darwin_alloc(sa: *const libc::sockaddr) -> *mut libc::sockaddr {`
- L1330: `pub unsafe extern "C" fn darwin_getifaddrs(ifap: *mut *mut DarwinIfaddrs) -> c_int {`
- L1401: `unsafe fn free_darwin_sockaddr(sa: *mut libc::sockaddr) {`
- L1414: `pub unsafe extern "C" fn darwin_freeifaddrs(mut ifa: *mut DarwinIfaddrs) {`
- L1431: `pub unsafe extern "C" fn darwin_getnameinfo(`
- L1468: `pub unsafe extern "C" fn darwin_recvmsg(`
- L1482: `pub unsafe extern "C" fn darwin_sendmsg(`
- L1498: `pub unsafe extern "C" fn darwin_poll(`
- L1512: `pub fn resolve_network_symbol(symbol_name: &str) -> Option<usize> {`
- L1566: `fn udp_loopback_roundtrip_and_sockaddr_translation() {`
- L1644: `fn kqueue_detects_pipe_readiness() {`

## `objc`

### `crates/objc/src/foundation_runloop.rs` (15 functions)

- L48: `fn runloops() -> &'static Mutex<std::collections::HashMap<usize, RunLoopState>> {`
- L51: `fn timers() -> &'static Mutex<std::collections::HashMap<usize, TimerState>> {`
- L55: `fn invoke_void_block(block: usize) {`
- L67: `fn invoke_timer_block(block: usize, timer: Id) {`
- L79: `extern "C" fn nsrunloop_current(_cls: Id, _cmd: Sel) -> Id {`
- L95: `extern "C" fn nsrunloop_main(_cls: Id, _cmd: Sel) -> Id {`
- L99: `extern "C" fn nsrunloop_perform_block(this: Id, _cmd: Sel, block: *mut c_void) {`
- L117: `extern "C" fn nsrunloop_add_timer(this: Id, _cmd: Sel, timer: Id, _mode: Id) {`
- L133: `extern "C" fn nstimer_timer_with_interval(`
- L159: `extern "C" fn nstimer_scheduled_timer_with_interval(`
- L176: `extern "C" fn nstimer_invalidate(this: Id, _cmd: Sel) {`
- L182: `extern "C" fn nstimer_is_valid(this: Id, _cmd: Sel) -> bool {`
- L190: `extern "C" fn nstimer_fire(this: Id, _cmd: Sel) {`
- L202: `pub fn pump_objc_runloop() {`
- L244: `pub fn register_runloop_classes() {`

### `crates/objc/src/lib.rs` (3 functions)

- L41: `extern "C" fn custom_answer(_self: Id, _cmd: Sel, x: i64, y: i64) -> i64 {`
- L46: `fn class_registration_and_msg_send_dispatch_work() {`
- L89: `fn swift_objc_weak_and_associated_hooks_work() {`

### `crates/objc/src/msg_send.rs` (3 functions)

- L168: `pub fn unloved_objc_msgSend();`
- L169: `pub fn unloved_objc_msgSendSuper2();`
- L170: `pub fn unloved_objc_msgSend_stret();`

### `crates/objc/src/runtime.rs` (79 functions)

- L45: `pub fn register_block_runtime(`
- L60: `pub(crate) fn block_kind(obj: Id) -> u8 {`
- L87: `pub(crate) fn copy_if_block(obj: Id) -> Option<Id> {`
- L102: `extern "C" fn block_copy_imp(this: Id, _cmd: Sel) -> Id {`
- L106: `extern "C" fn block_retain_imp(this: Id, _cmd: Sel) -> Id {`
- L110: `extern "C" fn block_release_imp(this: Id, _cmd: Sel) {`
- L114: `extern "C" fn block_autorelease_imp(this: Id, _cmd: Sel) -> Id {`
- L118: `fn class_alloc_headers() -> &'static std::sync::Mutex<Vec<usize>> {`
- L124: `fn alloc_objc_class(class: ObjcClass) -> *mut ObjcClass {`
- L138: `pub fn set_default_objc_vwt(vwt: usize) {`
- L168: `fn new() -> Self {`
- L182: `fn intern_selector(&mut self, name: &str) -> usize {`
- L192: `fn init_root_nsobject(&mut self) {`
- L337: `pub(crate) fn lookup_imp(&self, cls_addr: usize, sel_ptr: usize) -> Option<Imp> {`
- L361: `pub(crate) fn registry() -> &'static RwLock<ObjcRegistry> {`
- L373: `pub extern "C" fn objc_autorelease_pool_push() -> *mut c_void {`
- L381: `pub extern "C" fn objc_autorelease_pool_pop(token: *mut c_void) {`
- L400: `extern "C" fn nsobject_noop(_self: Id, _cmd: Sel) {}`
- L401: `extern "C" fn nsobject_init(this: Id, _cmd: Sel) -> Id {`
- L404: `extern "C" fn nsobject_self(this: Id, _cmd: Sel) -> Id {`
- L408: `extern "C" fn nsobject_alloc(cls: *mut ObjcClass, _cmd: Sel) -> Id {`
- L412: `extern "C" fn nsobject_alloc_with_zone(cls: *mut ObjcClass, _cmd: Sel, _zone: *mut c_void) -> Id {`
- L416: `extern "C" fn nsobject_new(cls: *mut ObjcClass, _cmd: Sel) -> Id {`
- L431: `extern "C" fn nsobject_dealloc(obj: Id, _cmd: Sel) {`
- L452: `extern "C" fn nsobject_conforms_to_protocol(_obj: Id, _cmd: Sel, _proto: *mut c_void) -> bool {`
- L456: `extern "C" fn nsobject_copy(obj: Id, _cmd: Sel) -> Id {`
- L460: `extern "C" fn nsobject_class(obj: Id, _cmd: Sel) -> *mut ObjcClass {`
- L464: `extern "C" fn nsobject_superclass(obj: Id, _cmd: Sel) -> *mut ObjcClass {`
- L469: `extern "C" fn nsobject_class_superclass(cls: *mut ObjcClass, _cmd: Sel) -> *mut ObjcClass {`
- L473: `extern "C" fn nsobject_is_kind_of_class(obj: Id, _cmd: Sel, target: *mut ObjcClass) -> bool {`
- L489: `extern "C" fn nsobject_responds_to_selector(obj: Id, _cmd: Sel, sel: Sel) -> bool {`
- L501: `extern "C" fn nsobject_instances_respond_to_selector(`
- L516: `extern "C" fn nsobject_hash(obj: Id, _cmd: Sel) -> usize {`
- L520: `extern "C" fn nsobject_is_equal(obj: Id, _cmd: Sel, other: Id) -> bool {`
- L524: `extern "C" fn objc_retain_imp(obj: Id, _cmd: Sel) -> Id {`
- L528: `extern "C" fn objc_release_imp(obj: Id, _cmd: Sel) {`
- L532: `extern "C" fn objc_autorelease_imp(obj: Id, _cmd: Sel) -> Id {`
- L539: `fn is_tagged_pointer(ptr_val: usize) -> bool {`
- L544: `pub extern "C" fn objc_alloc_instance(cls: *mut ObjcClass) -> Id {`
- L620: `pub fn is_tracked_objc_object(obj: Id) -> bool {`
- L632: `pub fn objc_allocation_size(obj: Id) -> Option<usize> {`
- L651: `pub extern "C" fn objc_retain(obj: Id) -> Id {`
- L683: `pub extern "C" fn objc_release(obj: Id) {`
- L747: `pub extern "C" fn objc_autorelease(obj: Id) -> Id {`
- L759: `pub extern "C" fn objc_autorelease_return_value(obj: Id) -> Id {`
- L763: `pub extern "C" fn objc_retain_autoreleased_return_value(obj: Id) -> Id {`
- L767: `pub extern "C" fn objc_retain_autorelease_return_value(obj: Id) -> Id {`
- L773: `pub unsafe extern "C" fn objc_store_strong(location: *mut Id, obj: Id) {`
- L791: `pub extern "C" fn sel_register_name(name: *const c_char) -> Sel {`
- L805: `pub unsafe extern "C" fn sel_get_name(sel: Sel) -> *const c_char {`
- L814: `pub unsafe extern "C" fn objc_get_class(name: *const c_char) -> *mut ObjcClass {`
- L829: `pub unsafe extern "C" fn objc_get_meta_class(name: *const c_char) -> *mut ObjcClass {`
- L840: `pub extern "C" fn object_get_class(obj: Id) -> *mut ObjcClass {`
- L859: `pub extern "C" fn class_get_superclass(cls: *mut ObjcClass) -> *mut ObjcClass {`
- L873: `pub extern "C" fn class_get_name(cls: *mut ObjcClass) -> *const c_char {`
- L886: `pub fn register_native_class(`
- L1020: `pub unsafe extern "C" fn objc_allocate_class_pair(`
- L1061: `pub extern "C" fn objc_register_class_pair(_cls: *mut ObjcClass) {}`
- L1064: `pub extern "C" fn class_add_method(`
- L1086: `pub fn register_external_class_superclass(`
- L1109: `pub fn is_registered_class(cls: *const ObjcClass) -> bool {`
- L1121: `pub fn class_image_path(cls: *mut ObjcClass) -> Option<String> {`
- L1137: `pub unsafe fn realize_guest_objc_sections(sections: &[(&str, usize, usize)]) {`
- L1146: `pub unsafe fn realize_guest_objc_sections_with_path(`
- L1160: `unsafe fn realize_selrefs(addr: usize, size: usize) {`
- L1174: `unsafe fn realize_classlist(addr: usize, size: usize, image_path: Option<&str>) {`
- L1186: `pub(crate) unsafe fn realize_single_guest_class(cls: *mut ObjcClass, image_path: Option<&str>) {`
- L1190: `unsafe fn realize_single_guest_class_depth(`
- L1380: `unsafe fn realize_catlist(addr: usize, size: usize) {`
- L1417: `unsafe fn extract_guest_methods(list_ptr: *const MethodList) -> Vec<(String, Imp)> {`
- L1476: `pub fn objc_lookup_imp_quiet(receiver: Id, sel: Sel) -> usize {`
- L1492: `pub fn set_trace_objc_thread(enabled: bool) {`
- L1499: `pub extern "C" fn unloved_objc_resolve_imp(receiver: Id, sel: Sel) -> usize {`
- L1566: `pub extern "C" fn unloved_objc_resolve_super2_imp(sup: *const ObjcSuper, sel: Sel) -> usize {`
- L1597: `pub extern "C" fn objc_sync_enter(_obj: Id) -> c_int {`
- L1601: `pub extern "C" fn objc_sync_exit(_obj: Id) -> c_int {`
- L1605: `pub extern "C" fn objc_personality_v0(`
- L1618: `pub extern "C" fn objc_exception_throw(exception: Id) -> ! {`
- L1626: `pub fn resolve_objc_symbol(symbol_name: &str) -> Option<usize> {`

### `crates/objc/src/swift_hooks.rs` (44 functions)

- L37: `fn hooks() -> &'static Mutex<ObjcSwiftHooks> {`
- L41: `fn weak_table() -> &'static Mutex<HashMap<usize, usize>> {`
- L45: `fn assoc_table() -> &'static Mutex<AssocMap> {`
- L49: `fn protocols() -> &'static Mutex<HashMap<String, usize>> {`
- L55: `pub unsafe extern "C" fn objc_realize_class_from_swift(`
- L66: `pub extern "C" fn objc_root_autorelease(obj: Id) -> Id {`
- L72: `pub unsafe extern "C" fn class_create_instance(cls: *mut ObjcClass, extra_bytes: usize) -> Id {`
- L92: `pub unsafe extern "C" fn objc_construct_instance(cls: *mut ObjcClass, bytes: *mut c_void) -> Id {`
- L108: `pub unsafe extern "C" fn objc_destruct_instance(obj: Id) -> *mut c_void {`
- L120: `pub unsafe extern "C" fn object_dispose(obj: Id) -> Id {`
- L133: `pub unsafe extern "C" fn object_set_class(obj: Id, cls: *mut ObjcClass) -> *mut ObjcClass {`
- L145: `pub extern "C" fn class_get_instance_size(cls: *mut ObjcClass) -> usize {`
- L164: `pub extern "C" fn class_is_meta_class(cls: *mut ObjcClass) -> bool {`
- L184: `pub unsafe extern "C" fn class_set_superclass(`
- L202: `pub extern "C" fn class_get_method_implementation(cls: *mut ObjcClass, sel: Sel) -> Imp {`
- L213: `pub extern "C" fn class_responds_to_selector(cls: *mut ObjcClass, sel: Sel) -> bool {`
- L217: `pub extern "C" fn class_get_class_method(cls: *mut ObjcClass, sel: Sel) -> Method {`
- L230: `pub extern "C" fn method_get_implementation(m: Method) -> Imp {`
- L236: `pub unsafe extern "C" fn class_copy_ivar_list(`
- L283: `pub unsafe extern "C" fn ivar_get_offset(ivar: Ivar) -> isize {`
- L298: `pub unsafe extern "C" fn objc_read_class_pair(`
- L314: `pub unsafe extern "C" fn objc_init_weak(location: *mut Id, new_obj: Id) -> Id {`
- L328: `pub unsafe extern "C" fn objc_store_weak(location: *mut Id, new_obj: Id) -> Id {`
- L334: `pub unsafe extern "C" fn objc_load_weak_retained(location: *mut Id) -> Id {`
- L348: `pub unsafe extern "C" fn objc_copy_weak(dst: *mut Id, src: *mut Id) {`
- L363: `pub unsafe extern "C" fn objc_move_weak(dst: *mut Id, src: *mut Id) {`
- L372: `pub unsafe extern "C" fn objc_destroy_weak(location: *mut Id) {`
- L385: `pub unsafe extern "C" fn objc_set_associated_object(`
- L414: `pub extern "C" fn objc_get_associated_object(object: Id, key: *const c_void) -> Id {`
- L432: `pub unsafe extern "C" fn objc_get_protocol(name: *const c_char) -> Protocol {`
- L451: `pub unsafe extern "C" fn protocol_get_name(p: Protocol) -> *const c_char {`
- L460: `pub extern "C" fn protocol_conforms_to_protocol(a: Protocol, b: Protocol) -> bool {`
- L464: `pub extern "C" fn class_conforms_to_protocol(_cls: *mut ObjcClass, _proto: Protocol) -> bool {`
- L470: `pub unsafe extern "C" fn objc_set_hook_get_class(`
- L484: `pub unsafe extern "C" fn objc_set_hook_get_image_name(`
- L498: `pub unsafe extern "C" fn objc_set_hook_lazy_class_namer(`
- L512: `pub unsafe extern "C" fn objc_add_load_image_func(func: *const c_void) {`
- L519: `pub extern "C" fn objc_alloc_with_zone(cls: *mut ObjcClass, _zone: *mut c_void) -> Id {`
- L523: `pub extern "C" fn objc_enumeration_mutation(obj: Id) -> ! {`
- L532: `pub extern "C" fn objc_retain_autorelease(obj: Id) -> Id {`
- L536: `pub extern "C" fn objc_unsafe_claim_autoreleased_return_value(obj: Id) -> Id {`
- L540: `pub extern "C" fn objc_retain_block(block: Id) -> Id {`
- L549: `pub unsafe extern "C" fn objc_set_property_nonatomic_copy(`
- L574: `pub fn resolve_swift_objc_hook_symbol(normalized: &str) -> Option<usize> {`

## `runtime`

### `crates/runtime/src/lib.rs` (1 functions)

- L42: `pub fn run_executable(path: &Path, args: &[String]) -> Result<i32, RuntimeError> {`

## `security`

### `crates/security/src/lib.rs` (23 functions)

- L38: `fn keychain() -> &'static Mutex<HashMap<String, Vec<u8>>> {`
- L181: `fn sec_constants() -> &'static HashMap<&'static str, usize> {`
- L195: `pub fn ensure_security_initialized() {`
- L205: `pub unsafe extern "C" fn sec_random_copy_bytes(`
- L231: `fn query_key(query: CFDictionaryRef) -> String {`
- L243: `pub unsafe extern "C" fn sec_item_add(`
- L273: `pub unsafe extern "C" fn sec_item_copy_matching(`
- L293: `pub extern "C" fn sec_item_delete(query: CFDictionaryRef) -> c_int {`
- L306: `pub extern "C" fn sec_certificate_create_with_data(`
- L313: `pub extern "C" fn sec_certificate_copy_data(cert: CFTypeRef) -> CFDataRef {`
- L317: `pub extern "C" fn sec_policy_create_basic_x509() -> CFTypeRef {`
- L321: `pub extern "C" fn sec_policy_create_ssl(_server: u8, _hostname: CFTypeRef) -> CFTypeRef {`
- L325: `pub extern "C" fn sec_trust_copy_certificates(_trust: CFTypeRef) -> CFArrayRef {`
- L331: `pub unsafe extern "C" fn sec_trust_create_with_certificates(`
- L346: `pub unsafe extern "C" fn sec_trust_get_trust_result(_trust: CFTypeRef, result: *mut u32) -> c_int {`
- L356: `pub extern "C" fn sec_trust_set_anchor_certificates(`
- L363: `pub extern "C" fn sec_trust_set_anchor_certificates_only(_trust: CFTypeRef, _only: u8) -> c_int {`
- L369: `pub fn resolve_security_symbol(symbol_name: &str) -> Option<usize> {`
- L410: `extern "C" fn sec_auth_denied() -> c_int {`
- L414: `extern "C" fn sec_err_unimplemented() -> c_int {`
- L418: `extern "C" fn sec_noop_zero() -> c_int {`
- L422: `extern "C" fn sec_null() -> *const c_void {`
- L434: `fn sec_random_and_keychain_store_work() {`

## `swift`

### `crates/swift/src/abi.rs` (106 functions)

- L191: `fn state_allocated_heap_objects() -> &'static Mutex<HashMap<usize, usize>> {`
- L196: `fn swift_state() -> &'static Mutex<SwiftRuntimeState> {`
- L226: `pub(crate) unsafe fn metadata_vwt(md: *const c_void) -> Option<&'static ValueWitnessTable> {`
- L247: `unsafe extern "C" fn pod_init_buf_with_copy_of_buf(`
- L264: `unsafe extern "C" fn enum_get_tag(enum_ptr: *const c_void, md: *const c_void) -> u32 {`
- L279: `unsafe extern "C" fn enum_destructive_project_data(_enum_ptr: *mut c_void, _md: *const c_void) {}`
- L281: `unsafe extern "C" fn enum_destructive_inject_tag(`
- L298: `unsafe extern "C" fn pod_destroy(_object: *mut c_void, _md: *const c_void) {}`
- L300: `unsafe extern "C" fn pod_assign_copy(`
- L311: `unsafe extern "C" fn pod_get_enum_tag_sp(`
- L343: `unsafe extern "C" fn pod_store_enum_tag_sp(`
- L375: `unsafe extern "C" fn bo_destroy(object: *mut c_void, _md: *const c_void) {`
- L382: `unsafe extern "C" fn bo_init_copy(`
- L395: `unsafe extern "C" fn bo_assign_copy(`
- L410: `unsafe extern "C" fn bo_init_take(`
- L421: `unsafe extern "C" fn bo_assign_take(`
- L434: `unsafe extern "C" fn bridge_destroy(object: *mut c_void, _md: *const c_void) {`
- L440: `unsafe extern "C" fn bridge_init_copy(`
- L453: `unsafe extern "C" fn bridge_assign_copy(`
- L468: `unsafe extern "C" fn any_destroy(object: *mut c_void, md: *const c_void) {`
- L487: `unsafe extern "C" fn any_init_copy(`
- L517: `unsafe extern "C" fn exist40_init_copy(`
- L531: `unsafe extern "C" fn exist40_init_take(`
- L542: `unsafe extern "C" fn exist40_assign_take(`
- L556: `unsafe extern "C" fn any_assign_copy(`
- L570: `unsafe extern "C" fn any_init_take(`
- L581: `unsafe extern "C" fn any_assign_take(`
- L704: `fn state_allocated_slow_ptrs() -> &'static Mutex<HashMap<usize, (usize, usize)>> {`
- L709: `pub extern "C" fn swift_slow_alloc(bytes: usize, align_mask: usize) -> *mut c_void {`
- L738: `pub unsafe extern "C" fn swift_slow_dealloc(`
- L759: `pub extern "C" fn swift_alloc_object(`
- L790: `pub extern "C" fn swift_init_stack_object(`
- L807: `pub fn swift_allocation_size(ptr: *const c_void) -> Option<usize> {`
- L825: `pub(crate) fn is_valid_heap_object(ptr_in: *mut c_void) -> bool {`
- L835: `pub extern "C" fn swift_retain(object: *mut c_void) -> *mut c_void {`
- L839: `pub extern "C" fn swift_retain_n(object: *mut c_void, n: u32) -> *mut c_void {`
- L854: `pub extern "C" fn swift_release(object: *mut c_void) {`
- L858: `pub extern "C" fn swift_release_n(object: *mut c_void, n: u32) {`
- L875: `pub unsafe extern "C" fn swift_dealloc_object(`
- L898: `pub unsafe extern "C" fn swift_dealloc_class_instance(`
- L908: `pub unsafe extern "C" fn swift_dealloc_partial_class_instance(`
- L918: `fn decode_bridge_object(object: *mut c_void) -> Option<*mut c_void> {`
- L936: `pub extern "C" fn swift_bridge_object_retain(object: *mut c_void) -> *mut c_void {`
- L943: `pub extern "C" fn swift_bridge_object_retain_n(object: *mut c_void, n: u32) -> *mut c_void {`
- L950: `pub extern "C" fn swift_bridge_object_release(object: *mut c_void) {`
- L956: `pub extern "C" fn swift_bridge_object_release_n(object: *mut c_void, n: u32) {`
- L962: `pub extern "C" fn swift_unknown_object_retain(object: *mut c_void) -> *mut c_void {`
- L966: `pub extern "C" fn swift_unknown_object_retain_n(object: *mut c_void, n: u32) -> *mut c_void {`
- L970: `pub extern "C" fn swift_unknown_object_release(object: *mut c_void) {`
- L974: `pub extern "C" fn swift_unknown_object_release_n(object: *mut c_void, n: u32) {`
- L978: `pub extern "C" fn swift_error_retain(error: *mut c_void) -> *mut c_void {`
- L982: `pub extern "C" fn swift_error_release(error: *mut c_void) {`
- L988: `pub unsafe extern "C" fn swift_weak_init(ref_slot: *mut usize, value: *mut c_void) -> *mut usize {`
- L997: `pub unsafe extern "C" fn swift_weak_assign(ref_slot: *mut usize, value: *mut c_void) -> *mut usize {`
- L1003: `pub unsafe extern "C" fn swift_weak_load_strong(ref_slot: *const usize) -> *mut c_void {`
- L1013: `pub unsafe extern "C" fn swift_weak_take_strong(ref_slot: *mut usize) -> *mut c_void {`
- L1024: `pub unsafe extern "C" fn swift_weak_destroy(ref_slot: *mut usize) {`
- L1032: `pub unsafe extern "C" fn swift_weak_copy_init(dest: *mut usize, src: *const usize) -> *mut usize {`
- L1039: `pub extern "C" fn swift_begin_access(`
- L1047: `pub extern "C" fn swift_end_access(_buffer: *mut c_void) {}`
- L1051: `pub unsafe extern "C" fn swift_once(`
- L1081: `fn objc_class_md_wrappers() -> &'static Mutex<HashMap<usize, usize>> {`
- L1086: `fn objc_md_unwrap_map() -> &'static Mutex<HashMap<usize, usize>> {`
- L1091: `fn unwrap_objc_class_metadata(metadata: *const c_void) -> *const c_void {`
- L1103: `pub extern "C" fn swift_get_objc_class_from_metadata(metadata: *const c_void) -> *const c_void {`
- L1107: `pub(crate) fn ensure_safe_objc_any_metadata(cls: *const c_void) -> usize {`
- L1138: `pub extern "C" fn swift_get_objc_class_metadata(the_class: *const c_void) -> *const c_void {`
- L1142: `pub extern "C" fn swift_get_initialized_objc_class(the_class: *mut c_void) -> *mut c_void {`
- L1146: `pub extern "C" fn swift_get_object_type(object: *mut c_void) -> *const c_void {`
- L1158: `pub extern "C" fn swift_get_foreign_type_metadata(`
- L1173: `pub extern "C" fn swift_get_witness_table(`
- L1199: `pub extern "C" fn swift_conforms_to_protocol(`
- L1211: `pub fn patch_null_class_generic_args(base: usize, len: usize) -> usize {`
- L1269: `fn swift_value_types() -> &'static Mutex<HashMap<usize, usize>> {`
- L1275: `pub(crate) fn record_swift_value_type(obj: usize, md: usize) {`
- L1284: `pub(crate) fn lookup_swift_value_type(obj: usize) -> Option<usize> {`
- L1309: `pub extern "C" fn swift_get_type_by_mangled_name_in_context(`
- L1357: `pub extern "C" fn swift_get_type_by_mangled_name_in_context2(`
- L1380: `pub extern "C" fn swift_get_generic_metadata(`
- L1507: `pub extern "C" fn swift_check_metadata_state(`
- L1527: `fn read_safe_type_layout(ptr_in: *const c_void) -> (usize, usize) {`
- L1544: `pub extern "C" fn swift_init_struct_metadata(`
- L1595: `pub(crate) fn is_addr_readable(addr: usize, len: usize) -> bool {`
- L1622: `fn is_addr_writable(addr: usize) -> bool {`
- L1652: `pub fn class_field_offsets_vector(md: usize) -> Option<usize> {`
- L1656: `fn class_field_vectors() -> &'static Mutex<HashMap<usize, usize>> {`
- L1661: `pub extern "C" fn swift_init_class_metadata2(`
- L1761: `fn build_swift_string_array_from_cf(items: &[usize]) -> *mut c_void {`
- L1782: `fn build_swift_any_array_from_cf(items: &[usize]) -> *mut c_void {`
- L1814: `pub(crate) fn swift_type_descriptor_name(target_type: *const c_void) -> Option<&'static str> {`
- L1843: `pub extern "C" fn swift_dynamic_cast(`
- L2012: `pub extern "C" fn swift_dynamic_cast_objc_class(`
- L2032: `pub extern "C" fn swift_dynamic_cast_objc_class_unconditional(`
- L2054: `pub extern "C" fn swift_deleted_method_error() -> ! {`
- L2076: `extern "C" fn swift_obj_retain(self_id: Id, _sel: Sel) -> Id {`
- L2080: `extern "C" fn swift_obj_release(self_id: Id, _sel: Sel) -> Id {`
- L2085: `extern "C" fn swift_obj_self(self_id: Id, _sel: Sel) -> Id {`
- L2089: `extern "C" fn swift_obj_responds_to(self_id: Id, _sel: Sel, a_sel: Sel) -> bool {`
- L2096: `pub fn register_swift_object_class() {`
- L2123: `pub fn swift_object_class_addr() -> usize {`
- L2130: `pub fn swift_object_metaclass_addr() -> usize {`
- L2135: `pub fn intern_descriptor(key: &str) -> usize {`
- L2158: `pub fn lookup_interned_descriptor_name(addr: usize) -> Option<String> {`
- L2165: `extern "C" fn default_witness_zero() -> usize {`
- L2169: `pub fn intern_witness_table(key: &str) -> usize {`
- L2182: `pub fn intern_objc_wrapper(cls_ptr: usize) -> usize {`

### `crates/swift/src/appkit_dispatch.rs` (17 functions)

- L70: `fn lookup_special_key(sym: &str) -> Option<usize> {`
- L97: `extern "C" fn nsevent_special_key(_self_ev: *const c_void) -> SwiftString {`
- L101: `extern "C" fn nssound_beep() {`
- L109: `fn monotonic_nanos() -> u64 {`
- L115: `extern "C" fn dispatch_time_now() -> u64 {`
- L119: `extern "C" fn dispatch_time_add_seconds(base_ns: u64, delta_secs: f64) -> u64 {`
- L131: `extern "C" fn dispatch_attr_concurrent_getter() -> u64 {`
- L134: `extern "C" fn dispatch_vnode_delete_getter() -> u64 {`
- L137: `extern "C" fn dispatch_vnode_write_getter() -> u64 {`
- L156: `fn work_item_registry(`
- L164: `extern "C" fn dispatch_work_item_init(`
- L195: `extern "C" fn dispatch_work_item_cancel(item: *mut c_void) {`
- L212: `extern "C" fn dispatch_queue_async_after(deadline_ns: u64, item: *mut c_void) {`
- L244: `extern "C" fn dispatch_source_make_vnode(`
- L254: `extern "C" fn dispatch_source_noop() {}`
- L256: `extern "C" fn dispatch_source_vnode_data(_src: *const c_void) -> u64 {`
- L262: `pub fn resolve_appkit_dispatch_symbol(sym: &str) -> Option<usize> {`

### `crates/swift/src/concurrency.rs` (19 functions)

- L16: `extern "C" fn priority_user_initiated_getter() -> u8 {`
- L19: `extern "C" fn priority_utility_getter() -> u8 {`
- L25: `fn task_locals() -> &'static Mutex<HashMap<usize, Vec<usize>>> {`
- L37: `pub fn yield_val(&mut self, v: u64) -> bool {`
- L45: `pub fn pop_next(&mut self) -> Option<u64> {`
- L49: `pub fn finish(&mut self) {`
- L54: `fn stream_registry() -> &'static Mutex<HashMap<usize, StreamQueue>> {`
- L59: `extern "C" fn conc_make_stream() -> *mut c_void {`
- L70: `extern "C" fn conc_stream_finish(stream: *mut c_void) {`
- L78: `extern "C" fn conc_clock_now_ns() -> u64 {`
- L83: `extern "C" fn conc_local_value_push(key: usize, value: usize) {`
- L89: `extern "C" fn conc_local_value_get(key: usize) -> usize {`
- L97: `extern "C" fn conc_local_value_pop(key: usize) {`
- L105: `extern "C" fn conc_main_executor() -> usize {`
- L110: `extern "C" fn conc_is_current_executor(_exec: usize) -> bool {`
- L114: `extern "C" fn conc_is_cancelled() -> bool {`
- L118: `extern "C" fn conc_noop() {}`
- L119: `extern "C" fn conc_zero() -> usize {`
- L125: `pub fn resolve_concurrency_symbol(sym: &str) -> Option<usize> {`

### `crates/swift/src/core_extra.rs` (43 functions)

- L69: `extern "C" fn swift_unowned_retain(obj: *mut c_void) -> *mut c_void {`
- L73: `extern "C" fn swift_unowned_release(obj: *mut c_void) {`
- L77: `extern "C" fn swift_unowned_retain_strong(obj: *mut c_void) -> *mut c_void {`
- L81: `unsafe extern "C" fn swift_weak_copy_assign(dest: *mut usize, src: *const usize) -> *mut usize {`
- L91: `unsafe extern "C" fn swift_weak_take_assign(dest: *mut usize, src: *mut usize) -> *mut usize {`
- L101: `unsafe extern "C" fn swift_weak_take_init(dest: *mut usize, src: *mut usize) -> *mut usize {`
- L112: `extern "C" fn swift_is_uniquely_referenced_non_null_bridge(obj: *mut c_void) -> bool {`
- L118: `extern "C" fn swift_dynamic_cast_unknown_class(`
- L125: `extern "C" fn swift_dynamic_cast_objc_protocol_conditional(`
- L137: `extern "C" fn swift_get_tuple_metadata(`
- L151: `extern "C" fn swift_get_tuple_metadata3(`
- L165: `extern "C" fn swift_get_function_metadata() -> *const c_void {`
- L169: `extern "C" fn swift_get_existential_metadata() -> *const c_void {`
- L173: `extern "C" fn swift_get_opaque_metadata() -> MetadataResponse {`
- L180: `extern "C" fn swift_get_type_by_mangled_name_state2(`
- L223: `fn unloved_assoc_conf_default_thunk();`
- L226: `extern "C" fn swift_get_associated_type_witness(`
- L242: `pub fn default_protocol_witness_table() -> usize {`
- L251: `extern "C" fn swift_get_associated_conformance_witness(`
- L267: `extern "C" fn swift_update_class_metadata2(`
- L277: `extern "C" fn swift_noop() {}`
- L284: `extern "C" fn swift_init_enum_single_payload(`
- L335: `extern "C" fn swift_store_enum_multi_payload() {}`
- L336: `extern "C" fn swift_is_escaping_closure_noop() -> bool {`
- L344: `extern "C" fn hasher_combine_u8(val: u8, hasher: *mut u64) {`
- L353: `extern "C" fn hasher_combine_u16(val: u16, hasher: *mut u64) {`
- L361: `extern "C" fn hasher_combine_u32(val: u32, hasher: *mut u64) {`
- L369: `extern "C" fn swift_stdlib_random(buf: *mut c_void, nbytes: usize) {`
- L380: `extern "C" fn swift_string_index_after(idx: u64) -> u64 {`
- L384: `extern "C" fn swift_string_index_before(idx: u64) -> u64 {`
- L388: `extern "C" fn swift_string_index_offset_by(idx: u64, off: isize) -> u64 {`
- L395: `extern "C" fn swift_string_utf8_distance(from: u64, to: u64) -> isize {`
- L399: `extern "C" fn swift_string_utf8_subscript(idx: u64, a: u64, b: u64) -> u8 {`
- L408: `extern "C" fn swift_string_lowercased(s: SwiftString) -> SwiftString {`
- L413: `extern "C" fn swift_string_has_suffix(suffix: SwiftString, s: SwiftString) -> bool {`
- L417: `extern "C" fn swift_char_is_letter(scalar: u32) -> bool {`
- L421: `extern "C" fn swift_minimum_merge_run_length(mut n: isize) -> isize {`
- L436: `extern "C" fn swift_duration_seconds(secs: f64) -> SwiftDuration {`
- L448: `extern "C" fn core_alloc_box() -> *mut c_void {`
- L453: `extern "C" fn core_zero() -> usize {`
- L457: `extern "C" fn swift_command_line_arguments() -> usize {`
- L461: `extern "C" fn swift_find_string_switch_case() -> isize {`
- L467: `pub fn resolve_core_extra_symbol(sym: &str) -> Option<usize> {`

### `crates/swift/src/foundation_extra.rs` (64 functions)

- L25: `extern "C" fn json_sorted_keys_getter() -> u64 {`
- L28: `extern "C" fn charset_newlines_getter() -> u64 {`
- L31: `extern "C" fn charset_ws_newlines_getter() -> u64 {`
- L34: `extern "C" fn date_distant_past_getter() -> f64 {`
- L38: `fn now_apple_secs() -> f64 {`
- L49: `extern "C" fn charset_contains(set_tag: u64, scalar: u32) -> bool {`
- L63: `extern "C" fn date_now() -> f64 {`
- L67: `extern "C" fn date_time_interval_since_now(d: f64) -> f64 {`
- L71: `extern "C" fn date_time_interval_since(lhs: f64, rhs: f64) -> f64 {`
- L75: `extern "C" fn date_gt(lhs: f64, rhs: f64) -> bool {`
- L79: `extern "C" fn date_eq(lhs: f64, rhs: f64) -> bool {`
- L92: `extern "C" fn uuid_init() -> SwiftUUID {`
- L111: `extern "C" fn uuid_eq(a: *const SwiftUUID, b: *const SwiftUUID) -> bool {`
- L119: `extern "C" fn index_set_init() -> *mut BTreeSet<usize> {`
- L129: `extern "C" fn index_set_insert(value: usize, set: *mut BTreeSet<usize>) -> IndexSetInsertResult {`
- L144: `extern "C" fn index_set_is_empty(set: *const BTreeSet<usize>) -> bool {`
- L156: `fn rust_to_swift_string(s: &str) -> SwiftString {`
- L160: `extern "C" fn ns_localized_string(`
- L214: `extern "C" fn string_localized_resource_init(s: SwiftString) -> SwiftString {`
- L218: `extern "C" fn string_trim_chars(s: SwiftString, set_tag: u64) -> SwiftString {`
- L228: `extern "C" fn string_capitalized(s: SwiftString) -> SwiftString {`
- L252: `extern "C" fn string_components_by_charset_inner(`
- L288: `extern "C" fn string_components_separated_by_charset() {`
- L298: `extern "C" fn string_components_separated_by_charset(_charset: *const c_void) -> *mut c_void {`
- L302: `extern "C" fn ns_array_make_iterator_inner(sret: *mut usize, array: *const c_void) {`
- L313: `extern "C" fn ns_fast_enum_iterator_next_inner(sret: *mut usize, iter: *mut usize) {`
- L367: `extern "C" fn ns_array_make_iterator() {`
- L377: `extern "C" fn ns_array_make_iterator() {}`
- L381: `extern "C" fn ns_fast_enum_iterator_next() {`
- L391: `extern "C" fn ns_fast_enum_iterator_next() {}`
- L393: `extern "C" fn string_removing_percent_encoding(s: SwiftString) -> SwiftString {`
- L415: `extern "C" fn string_contains(haystack: SwiftString, needle: SwiftString) -> bool {`
- L419: `extern "C" fn string_from_utf16(ptr: *const u16, count: isize) -> SwiftString {`
- L429: `extern "C" fn url_application_support_dir() -> *mut c_void {`
- L439: `extern "C" fn url_documents_dir() -> *mut c_void {`
- L452: `unsafe extern "C" fn notification_bridge_from_objc_inner(sret: *mut usize, ns_notif: *mut c_void) {`
- L464: `extern "C" fn swift_notification_bridge_from_objc() {`
- L475: `extern "C" fn swift_notification_bridge_from_objc() {}`
- L477: `unsafe extern "C" fn notification_name_inner(self_ptr: *const usize) -> *mut c_void {`
- L492: `unsafe extern "C" fn notification_object_inner(sret: *mut [usize; 4], self_ptr: *const usize) {`
- L517: `unsafe extern "C" fn notification_user_info_inner(self_ptr: *const usize) -> *mut c_void {`
- L538: `extern "C" fn swift_notification_name() {`
- L547: `extern "C" fn swift_notification_name() {}`
- L551: `extern "C" fn swift_notification_object() {`
- L561: `extern "C" fn swift_notification_object() {}`
- L565: `extern "C" fn swift_notification_user_info() {`
- L574: `extern "C" fn swift_notification_user_info() {}`
- L576: `unsafe extern "C" fn any_hashable_init_inner(`
- L613: `extern "C" fn swift_any_hashable_init() {`
- L626: `extern "C" fn swift_any_hashable_init() {}`
- L628: `fn any_hashable_as_string(slot: &[u64; 5]) -> Option<String> {`
- L642: `unsafe extern "C" fn any_hashable_raw_hash_value_inner(`
- L664: `extern "C" fn swift_any_hashable_raw_hash_value() {`
- L674: `extern "C" fn swift_any_hashable_raw_hash_value() {}`
- L676: `unsafe extern "C" fn any_hashable_hash_value_inner(self_ptr: *const [u64; 5]) -> isize {`
- L682: `extern "C" fn swift_any_hashable_hash_value() {`
- L691: `extern "C" fn swift_any_hashable_hash_value() {}`
- L693: `unsafe extern "C" fn any_hashable_hash_into_inner(hasher: *mut u64, self_ptr: *const [u64; 5]) {`
- L709: `extern "C" fn swift_any_hashable_hash_into() {`
- L718: `extern "C" fn swift_any_hashable_hash_into() {}`
- L720: `extern "C" fn swift_any_hashable_eq(lhs: *const [u64; 5], rhs: *const [u64; 5]) -> bool {`
- L732: `extern "C" fn foundation_zero() -> usize {`
- L736: `extern "C" fn foundation_noop() {}`
- L740: `pub fn resolve_foundation_extra_symbol(sym: &str) -> Option<usize> {`

### `crates/swift/src/lib.rs` (4 functions)

- L42: `pub fn ensure_swift_initialized() {`
- L50: `pub fn resolve_swift_symbol(symbol: &str) -> Option<usize> {`
- L172: `fn resolves_core_abi_symbols_and_runs_arc_and_string() {`
- L204: `unsafe extern "C" fn bump(ctx: *mut c_void) {`

### `crates/swift/src/network_and_ui.rs` (67 functions)

- L37: `extern "C" fn stub_zero() -> usize {`
- L41: `extern "C" fn stub_true() -> bool {`
- L45: `extern "C" fn stub_void() {}`
- L47: `extern "C" fn swift_alloc_error(`
- L66: `extern "C" fn swift_array_destroy(begin: *mut c_void, count: usize, element_md: *const c_void) {`
- L81: `extern "C" fn swift_array_init_take(`
- L109: `extern "C" fn swift_get_tuple_type_metadata2(`
- L130: `extern "C" fn swift_coro_frame_alloc(size: usize, _type_id: usize) -> *mut c_void {`
- L134: `extern "C" fn swift_get_dynamic_type(`
- L143: `extern "C" fn swift_stdlib_is_stack_allocation_safe(size: usize, _align: usize) -> bool {`
- L147: `extern "C" fn swift_unexpected_error(`
- L164: `extern "C" fn swift_make_box_unique(`
- L190: `extern "C" fn swift_command_line_argc() -> i32 {`
- L194: `extern "C" fn swift_command_line_argv() -> *mut *mut c_char {`
- L203: `extern "C" fn swift_string_count(a: u64, b: u64) -> isize {`
- L212: `extern "C" fn swift_string_from_cstr(cstr: *const c_char) -> SwiftString {`
- L220: `extern "C" fn swift_string_has_prefix(pa: u64, pb: u64, sa: u64, sb: u64) -> bool {`
- L238: `extern "C" fn swift_string_from_utf8_repairing_inner(`
- L268: `extern "C" fn swift_string_from_utf8_repairing_abi() {`
- L283: `extern "C" fn swift_string_from_utf8_repairing_abi(buf: *const u8, len: usize) -> RepairResult {`
- L292: `extern "C" fn swift_string_object_shared_utf8(a: u64, b: u64) -> PairUsize {`
- L304: `extern "C" fn swift_hasher_hash_seed(seed: isize, val: u64) -> isize {`
- L311: `extern "C" fn swift_is_os_version_at_least_3(major: isize, minor: isize, patch: isize) -> bool {`
- L315: `extern "C" fn swift_locale_current() -> *mut c_void {`
- L319: `extern "C" fn swift_locale_identifier(a: u64, b: u64) -> *mut c_void {`
- L327: `extern "C" fn swift_locale_lang_code(_loc: *const c_void) -> SwiftString {`
- L331: `extern "C" fn swift_locale_currency_code(_loc: *const c_void) -> SwiftString {`
- L335: `extern "C" fn swift_locale_currency_symbol(_loc: *const c_void) -> SwiftString {`
- L339: `extern "C" fn swift_url_path(url: Id) -> SwiftString {`
- L371: `fn unloved_swift_url_path_thunk();`
- L374: `extern "C" fn swift_url_is_file_url(_url: Id) -> bool {`
- L378: `extern "C" fn swift_url_appending_component(comp_a: u64, comp_b: u64, url: Id) -> Id {`
- L439: `fn unloved_swift_url_append_component_thunk();`
- L442: `extern "C" fn swift_url_appending_path(comp_a: u64, comp_b: u64, _is_dir: bool, url: Id) -> Id {`
- L456: `extern "C" fn swift_uuid_string(_uuid: *const c_void) -> SwiftString {`
- L460: `extern "C" fn swift_nw_path_status(_path: *const c_void) -> u8 {`
- L465: `extern "C" fn swift_dispatch_queue_init() -> *mut c_void {`
- L475: `pub extern "C" fn swift_array_allocate_buffer_uninitialized(`
- L509: `extern "C" fn swift_array_cond_bridge_from_objc(`
- L521: `extern "C" fn swift_nw_path_monitor_init() -> *mut c_void {`
- L525: `extern "C" fn swift_task_create(`
- L542: `extern "C" fn swift_data_bridge_from_objc(ns_data: Id) -> SwiftDataPair {`
- L552: `extern "C" fn swift_data_bridge_to_objc(data: SwiftDataPair) -> Id {`
- L563: `extern "C" fn swift_data_storage_bytes(storage: Id) -> *const u8 {`
- L570: `extern "C" fn swift_data_storage_length(storage: Id) -> isize {`
- L577: `extern "C" fn swift_data_storage_offset(_storage: Id) -> isize {`
- L581: `extern "C" fn swift_array_bridge_from_objc(ns_array: Id, elem_md: *const c_void) -> *mut c_void {`
- L680: `pub extern "C" fn swift_array_bridge_to_objc(storage: *const c_void) -> Id {`
- L772: `extern "C" fn swift_nsdictionary_init_literal(storage: *const c_void) -> Id {`
- L825: `extern "C" fn swift_nsarray_init_literal(storage: *const c_void) -> Id {`
- L881: `extern "C" fn swift_nsnumber_bool_literal(value: bool) -> Id {`
- L887: `extern "C" fn swift_cgfloat_init_truncating(num: Id) -> f64 {`
- L900: `extern "C" fn swift_store_new_obj() -> *mut c_void {`
- L904: `extern "C" fn swift_fatal_set_hashable(md: *const c_void) -> ! {`
- L909: `pub(crate) fn alloc_set_storage(min_cap: usize, element_md: *const c_void) -> *mut c_void {`
- L950: `extern "C" fn swift_set_init_min_capacity(`
- L958: `extern "C" fn swift_set_storage_resize_impl(`
- L975: `extern "C" fn swift_set_storage_resize() {`
- L983: `extern "C" fn swift_set_storage_copy_impl(`
- L997: `extern "C" fn swift_set_storage_copy() {`
- L1005: `pub(crate) fn alloc_dict_storage(min_cap: usize) -> *mut c_void {`
- L1040: `extern "C" fn swift_dict_storage_resize(`
- L1053: `extern "C" fn swift_dict_storage_copy(original: *const c_void) -> *mut c_void {`
- L1062: `extern "C" fn swift_nslog(a: u64, b: u64, _args: *const c_void) {`
- L1083: `fn unloved_swift_throw_unsupported();`
- L1087: `extern "C" fn unloved_swift_make_unsupported_error() -> *mut c_void {`
- L1093: `pub fn resolve_network_and_ui_symbol(normalized: &str) -> Option<usize> {`

### `crates/swift/src/overlays.rs` (44 functions)

- L135: `pub extern "C" fn swift_string_builtin_literal(`
- L148: `pub fn swift_string_from_bytes(bytes: &[u8], is_ascii: bool) -> SwiftString {`
- L186: `pub fn swift_string_to_rust(s: SwiftString) -> String {`
- L213: `pub extern "C" fn swift_string_bridge_to_objc(s: SwiftString) -> Id {`
- L218: `pub extern "C" fn swift_string_uncond_bridge_from_objc(ns: Id) -> SwiftString {`
- L228: `pub extern "C" fn swift_string_with_cstring(`
- L251: `pub extern "C" fn swift_allocate_uninitialized_array(`
- L291: `unsafe fn deref_stdio(sym: &str) -> *mut libc::FILE {`
- L304: `pub extern "C" fn swift_darwin_stdout() -> *mut libc::FILE {`
- L308: `pub extern "C" fn swift_darwin_stderr() -> *mut libc::FILE {`
- L312: `pub extern "C" fn swift_darwin_stdin() -> *mut libc::FILE {`
- L316: `pub extern "C" fn swift_double_greatest_finite_magnitude() -> f64 {`
- L320: `pub extern "C" fn swift_assertion_failure_static(`
- L361: `pub extern "C" fn swift_assertion_failure_string(`
- L392: `pub extern "C" fn swift_url_file_url_with_path(count_and_flags: u64, obj: u64) -> Id {`
- L411: `pub extern "C" fn swift_url_bridge_to_objc(url_obj: Id) -> Id {`
- L451: `fn unloved_swift_url_file_url_with_path_thunk();`
- L452: `fn unloved_swift_url_bridge_to_objc_thunk();`
- L455: `pub extern "C" fn swift_date_now() -> f64 {`
- L466: `pub extern "C" fn swift_date_time_interval_since_1970(apple_secs: f64) -> f64 {`
- L470: `pub extern "C" fn swift_string_utf8_cstring(count_and_flags: u64, obj: u64) -> *mut c_void {`
- L492: `pub extern "C" fn swift_array_append(`
- L503: `pub extern "C" fn swift_indexing_iterator_make() {`
- L515: `extern "C" fn swift_indexing_iterator_make_impl(`
- L531: `pub extern "C" fn swift_indexing_iterator_next() {`
- L542: `extern "C" fn swift_indexing_iterator_next_impl(`
- L575: `pub extern "C" fn swift_raw_rep_hash_value(_self_ptr: *const c_void) -> isize {`
- L579: `pub extern "C" fn swift_raw_rep_raw_hash_value(seed: isize, _self_ptr: *const c_void) -> isize {`
- L583: `pub extern "C" fn swift_raw_rep_hash_into(_hasher: *mut c_void, _self_ptr: *const c_void) {}`
- L585: `pub extern "C" fn swift_raw_rep_eq(lhs: *const c_void, rhs: *const c_void) -> bool {`
- L592: `pub extern "C" fn swift_comparable_min(`
- L622: `pub extern "C" fn swift_get_va_list(_args: *mut c_void) -> *mut c_void {`
- L626: `pub extern "C" fn swift_sequence_reduce(`
- L660: `pub extern "C" fn swift_darwin_errno() -> i32 {`
- L664: `pub extern "C" fn swift_posix_error_init_raw(raw: i32) -> u16 {`
- L672: `pub extern "C" fn swift_objc_nsobject_eq(lhs: Id, rhs: Id) -> bool {`
- L676: `pub extern "C" fn swift_task_alloc(size: usize) -> *mut c_void {`
- L682: `pub unsafe extern "C" fn swift_task_dealloc(ptr_in: *mut c_void) {`
- L686: `pub extern "C" fn swift_task_switch(_resume_fn: *const c_void, _new_executor: usize, _arg: usize) {}`
- L688: `pub extern "C" fn swift_main_actor_shared() -> *mut c_void {`
- L693: `pub extern "C" fn swift_dispatch_qos_unspecified() -> u64 {`
- L697: `pub extern "C" fn swift_os_log_type_error() -> u8 {`
- L702: `pub fn resolve_overlay_symbol(normalized: &str) -> Option<usize> {`
- L967: `fn darwin_stdio_overlays_resolve_host_streams() {`

### `crates/swift/src/stdlib_extra.rs` (66 functions)

- L48: `unsafe fn vwt_of(md: *const c_void) -> Option<&'static ValueWitnessTable> {`
- L60: `pub extern "C" fn swift_alloc_box(md: *const c_void) -> BoxPair {`
- L76: `pub extern "C" fn swift_init_static_object(md: *const c_void, obj: *mut c_void) -> *mut c_void {`
- L87: `pub extern "C" fn swift_set_deallocating(_obj: *mut c_void) {}`
- L89: `pub extern "C" fn swift_is_uniquely_referenced_non_objc_non_null_bridge(obj: *mut c_void) -> bool {`
- L102: `pub extern "C" fn swift_array_init_with_copy(`
- L129: `pub extern "C" fn swift_allocate_generic_class_metadata(`
- L225: `pub extern "C" fn swift_allocate_generic_value_metadata(`
- L266: `fn resolve_rel_ptr(field_addr: usize) -> usize {`
- L278: `fn singleton_in_progress() -> &'static std::sync::Mutex<std::collections::HashSet<usize>> {`
- L290: `pub extern "C" fn swift_get_singleton_metadata(`
- L424: `pub extern "C" fn swift_get_type_by_mangled_name_in_context_in_md_state(`
- L434: `pub extern "C" fn swift_dynamic_cast_class(`
- L441: `pub extern "C" fn swift_dynamic_cast_metatype(`
- L452: `pub extern "C" fn swift_is_class_type(md: *const c_void) -> bool {`
- L460: `pub extern "C" fn swift_get_enum_tag_single_payload_generic(`
- L472: `pub extern "C" fn swift_store_enum_tag_single_payload_generic(`
- L492: `pub extern "C" fn swift_get_error_value(`
- L510: `pub extern "C" fn swift_will_throw(_error: *mut c_void) {}`
- L512: `pub extern "C" fn swift_get_key_path(_pattern: *const c_void, _args: *const c_void) -> *mut c_void {`
- L516: `pub extern "C" fn swift_report_unimplemented_initializer(`
- L548: `pub extern "C" fn swift_is_os_version_at_least(`
- L568: `pub extern "C" fn swift_hasher_init_seed_impl(seed: isize, out: *mut u64) {`
- L575: `pub extern "C" fn swift_hasher_init_seed() {`
- L584: `pub extern "C" fn swift_hasher_init_empty() {`
- L593: `extern "C" fn swift_hasher_combine_impl(value: u64, hasher: *mut u64) {`
- L603: `pub extern "C" fn swift_hasher_combine() {`
- L611: `pub extern "C" fn swift_hasher_combine_usize(value: usize, hasher: *mut u64) {`
- L615: `pub extern "C" fn swift_hasher_finalize_impl(hasher: *mut u64) -> isize {`
- L624: `pub extern "C" fn swift_hasher_finalize() {`
- L636: `pub extern "C" fn swift_string_hash_into(hasher: *mut u64, a: u64, b: u64) {`
- L646: `pub extern "C" fn swift_string_hash_value(a: u64, b: u64) -> isize {`
- L653: `pub extern "C" fn swift_string_compare_smol_check(`
- L676: `pub extern "C" fn swift_string_append() {`
- L685: `extern "C" fn swift_string_append_impl(a: u64, b: u64, self_str: *mut SwiftString) {`
- L698: `pub extern "C" fn swift_string_from_substring(`
- L710: `pub extern "C" fn swift_string_guts_grow(_min_cap: usize, _self_ptr: *mut c_void) {}`
- L712: `pub extern "C" fn swift_string_encoding_utf8() -> usize {`
- L716: `pub extern "C" fn swift_string_data_using(`
- L734: `pub extern "C" fn swift_string_init_data_encoding(`
- L752: `pub extern "C" fn swift_string_bridge_opt_objc(ns: Id, out_opt: *mut SwiftString) {`
- L770: `pub extern "C" fn swift_string_cond_bridge_objc(ns: Id, out_opt: *mut SwiftString) -> bool {`
- L778: `pub extern "C" fn swift_storage_alloc(cap: usize) -> *mut c_void {`
- L782: `pub extern "C" fn swift_set_storage_alloc(cap: usize) -> *mut c_void {`
- L786: `pub extern "C" fn swift_array_adopt_storage(storage: *mut c_void, count: usize) -> PairPtr {`
- L805: `pub extern "C" fn swift_bool_bridge_to_objc(val: bool) -> Id {`
- L818: `pub extern "C" fn swift_bridge_any_object_to_any() {`
- L828: `extern "C" fn swift_bridge_any_object_to_any_impl(out_any: *mut usize, object: *mut c_void) {`
- L861: `pub extern "C" fn swift_bridge_anything_to_objc(`
- L1012: `pub(crate) extern "C" fn swift_dict_bridge_from_objc(dict: Id) -> *mut c_void {`
- L1091: `pub(crate) extern "C" fn swift_dict_any_hashable_bridge_from_objc(dict: Id) -> *mut c_void {`
- L1171: `extern "C" fn swift_dict_bridge_to_objc(`
- L1286: `pub extern "C" fn swift_bridge_to_objc_passthrough(obj: *const c_void) -> Id {`
- L1290: `pub extern "C" fn swift_cocoa_array_end_index(_arr: Id) -> isize {`
- L1294: `pub extern "C" fn swift_dispatch_queue_main() -> Id {`
- L1298: `pub extern "C" fn swift_dispatch_queue_async(`
- L1335: `pub extern "C" fn swift_print(`
- L1344: `pub extern "C" fn swift_type_name(md: *const c_void, _qualified: bool) -> SwiftString {`
- L1357: `pub extern "C" fn swift_noop_ret_zero() -> usize {`
- L1361: `pub extern "C" fn swift_combine_new_object() -> *mut c_void {`
- L1365: `pub extern "C" fn swift_stub_void() {}`
- L1367: `pub extern "C" fn swift_assertion_failure_short(`
- L1384: `pub fn resolve_extra_symbol(normalized: &str) -> Option<usize> {`
- L1546: `fn unloved_swift_dispatch_sync();`
- L1550: `fn swift_dispatch_queue_sync_shim() -> *const () {`
- L1555: `fn swift_dispatch_queue_sync_shim() -> *const () {`

### `crates/swift/src/symbolic.rs` (11 functions)

- L14: `fn optional_cache() -> &'static Mutex<HashMap<usize, usize>> {`
- L22: `pub(crate) fn wrap_optional_metadata(inner_md: usize) -> usize {`
- L75: `fn apply_optional_suffix(bytes: &[u8], mut md: usize, mut cur: usize) -> (usize, usize) {`
- L83: `fn in_progress() -> &'static Mutex<HashSet<(usize, usize)>> {`
- L88: `fn read_rel_ptr(addr: usize) -> usize {`
- L100: `fn resolve_symbolic_desc(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {`
- L128: `fn invoke_descriptor_accessor(desc: usize, args: &[usize]) -> Option<*const c_void> {`
- L185: `fn parse_one_type(bytes: &[u8], mut pos: usize, depth: usize) -> Option<(usize, usize)> {`
- L313: `pub(crate) fn resolve_objc_mangled_class(bytes: &[u8]) -> Option<usize> {`
- L342: `pub fn resolve_symbolic_type_name(bytes: &[u8]) -> Option<*const c_void> {`
- L368: `fn optional_wrapper_reserves_tag_byte_when_no_extra_inhabitants() {`

## `swiftdata`

### `crates/swiftdata/src/lib.rs` (35 functions)

- L46: `pub fn allocate(entity_tag: u64) -> Self {`
- L83: `pub fn new(store_path: Option<PathBuf>, allow_save: bool) -> Self {`
- L93: `pub fn insert(&mut self, entity_tag: u64, mut rec: BackingRecord) -> PersistentIdentifier {`
- L106: `pub fn delete(&mut self, id: PersistentIdentifier) -> bool {`
- L116: `pub fn fetch(&self, entity_tag: Option<u64>) -> Vec<BackingRecord> {`
- L130: `pub fn fetch_count(&self, entity_tag: Option<u64>) -> usize {`
- L137: `pub fn save(&mut self) -> Result<(), SwiftDataError> {`
- L159: `fn store_registry() -> &'static Mutex<HashMap<usize, ModelStore>> {`
- L212: `extern "C" fn sd_cloudkit_auto_getter() -> u8 {`
- L217: `pub fn create_model_context(store: ModelStore) -> *mut c_void {`
- L225: `extern "C" fn sd_ma_container(_req: usize) -> MetadataResponse {`
- L231: `extern "C" fn sd_ma_persistent_id(_req: usize) -> MetadataResponse {`
- L237: `extern "C" fn sd_ma_model_config(_req: usize) -> MetadataResponse {`
- L243: `extern "C" fn sd_ma_schema(_req: usize) -> MetadataResponse {`
- L250: `extern "C" fn sd_model_container_init() -> *mut c_void {`
- L260: `extern "C" fn sd_model_container_main_context_impl(container: *mut c_void) -> *mut c_void {`
- L274: `extern "C" fn sd_model_container_main_context() {`
- L282: `extern "C" fn sd_model_context_save_impl(ctx: *mut c_void) {`
- L295: `extern "C" fn sd_model_context_save() {`
- L303: `extern "C" fn sd_model_context_fetch_count_impl(ctx: *mut c_void) -> isize {`
- L319: `extern "C" fn sd_model_context_fetch_count() {`
- L327: `extern "C" fn sd_model_context_fetch_impl(ctx: *mut c_void) -> *const c_void {`
- L365: `extern "C" fn sd_model_context_fetch() {`
- L373: `fn model_entity_tag(model: *mut c_void) -> u64 {`
- L380: `fn model_id_for() -> &'static Mutex<HashMap<usize, PersistentIdentifier>> {`
- L385: `extern "C" fn sd_model_context_insert_impl(model: *mut c_void, ctx: *mut c_void) {`
- L405: `extern "C" fn sd_model_context_insert() {`
- L413: `extern "C" fn sd_model_context_delete_impl(model: *mut c_void, ctx: *mut c_void) {`
- L432: `extern "C" fn sd_model_context_delete() {`
- L442: `pub fn total_persisted_records() -> usize {`
- L450: `extern "C" fn sd_model_context_noop() {}`
- L452: `extern "C" fn sd_persistent_id_eq(`
- L465: `pub fn resolve_swiftdata_symbol(symbol_name: &str) -> Option<usize> {`
- L556: `fn model_store_crud_and_json_persistence() {`
- L580: `fn resolves_core_swiftdata_symbols() {`

## `swiftui`

### `crates/swiftui/src/builders.rs` (37 functions)

- L22: `pub fn begin_container() {`
- L28: `pub fn end_container() -> Vec<ViewNode> {`
- L33: `pub fn push_node(node: ViewNode) {`
- L43: `pub fn capture_children<F: FnOnce()>(f: F) -> Vec<ViewNode> {`
- L52: `unsafe extern "C" fn call_swift_closure_sret(`
- L69: `fn invoke_builder_closure(content_fn: usize, content_ctx: *mut c_void) -> Vec<ViewNode> {`
- L89: `fn leak_node(node: ViewNode) -> SwiftUiViewHandle {`
- L101: `pub fn read_view_node(ptr: *const c_void) -> Option<ViewNode> {`
- L116: `extern "C" fn text_init_string(a: u64, b: u64) -> SwiftUiViewHandle {`
- L128: `extern "C" fn text_init_localized_key(a: u64, b: u64) -> SwiftUiViewHandle {`
- L137: `extern "C" fn text_field_init(a: u64, b: u64) -> SwiftUiViewHandle {`
- L146: `extern "C" fn any_view_passthrough(view_ptr: *const c_void) -> SwiftUiViewHandle {`
- L153: `extern "C" fn tuple_view_passthrough(val_ptr: *const c_void) -> SwiftUiViewHandle {`
- L163: `extern "C" fn list_container_init(`
- L175: `extern "C" fn lazy_vstack_init(`
- L194: `extern "C" fn vstack_init(`
- L212: `extern "C" fn hstack_init(`
- L230: `extern "C" fn scroll_view_init(`
- L251: `extern "C" fn control_group_init(content_fn: usize, content_ctx: *mut c_void) -> SwiftUiViewHandle {`
- L259: `extern "C" fn modifier_noop() -> usize {`
- L263: `extern "C" fn text_modifier_passthrough(self_val: SwiftUiViewHandle) -> SwiftUiViewHandle {`
- L267: `extern "C" fn text_font_modifier(`
- L284: `extern "C" fn view_padding_modifier(`
- L308: `extern "C" fn divider_init() -> SwiftUiViewHandle {`
- L312: `extern "C" fn spacer_init(min_len: f64) -> SwiftUiViewHandle {`
- L322: `extern "C" fn image_system_name(a: u64, b: u64) -> SwiftUiViewHandle {`
- L330: `extern "C" fn button_init_text(a: u64, b: u64) -> SwiftUiViewHandle {`
- L338: `extern "C" fn button_init_action_label(`
- L359: `extern "C" fn label_init_text_image(a: u64, b: u64) -> SwiftUiViewHandle {`
- L371: `extern "C" fn toggle_init_label(`
- L383: `extern "C" fn labeled_content_init(`
- L398: `extern "C" fn link_init(`
- L410: `extern "C" fn progress_view_init() -> SwiftUiViewHandle {`
- L420: `extern "C" fn call_body_thunk(_arg0: usize, _body_fn: usize, _body_ctx: usize) {`
- L434: `pub fn resolve_view_builder_symbol(normalized: &str) -> Option<usize> {`
- L532: `fn builder_stack_collects_nested_views() {`
- L551: `fn padding_modifier_wraps_child_node() {`

### `crates/swiftui/src/clipboard_ui.rs` (32 functions)

- L26: `pub fn classify(text: &str) -> Self {`
- L47: `pub fn badge(self) -> Option<&'static str> {`
- L57: `fn looks_like_code(s: &str) -> bool {`
- L77: `fn default_one() -> u32 {`
- L82: `pub fn now_unix() -> u64 {`
- L91: `pub fn relative_time(copied_at: u64, now: u64) -> String {`
- L121: `fn default_true() -> bool {`
- L125: `fn default_max_history() -> usize {`
- L130: `fn default() -> Self {`
- L143: `pub fn cycle_max_history(&mut self) {`
- L171: `pub fn default_path() -> Option<PathBuf> {`
- L185: `pub fn load_from(path: &PathBuf) -> Self {`
- L213: `pub fn save_to(&self, path: &PathBuf) {`
- L224: `pub fn record_copy(&mut self, text: String, now: u64) -> bool {`
- L251: `pub fn prune(&mut self) {`
- L268: `pub fn filtered_indices(&self, query: &str) -> Vec<usize> {`
- L293: `pub fn clear_unpinned(&mut self) {`
- L297: `pub fn toggle_pin(&mut self, index: usize) -> bool {`
- L305: `pub fn delete(&mut self, index: usize) -> bool {`
- L313: `pub fn mark_recopied(&mut self, index: usize, now: u64) {`
- L323: `pub fn fuzzy_match(haystack: &str, needle: &str) -> bool {`
- L364: `pub fn for_dark(dark: bool) -> Self {`
- L504: `pub fn compute(w: f64, h: f64, prefs: &Preferences, mode: UiMode) -> Self {`
- L609: `pub fn contains(r: LayoutRect, x: f64, y: f64) -> bool {`
- L617: `pub fn wrap_lines(text: &str, max_width: f64, font_size: f64, max_lines: usize) -> Vec<String> {`
- L665: `fn draw_small_btn(fb: &mut Framebuffer, r: LayoutRect, label: &str, active: bool, pal: Palette) {`
- L687: `pub fn paint_panel(fb: &mut Framebuffer, ctx: &RenderCtx<'_>) {`
- L851: `fn paint_history(fb: &mut Framebuffer, m: PanelMetrics, ctx: &RenderCtx<'_>, pal: Palette) {`
- L1057: `fn paint_preferences(fb: &mut Framebuffer, m: PanelMetrics, prefs: &Preferences, pal: Palette) {`
- L1161: `fn dedup_pin_clear_and_prune_preserve_pins() {`
- L1187: `fn fuzzy_match_and_entry_kind_work() {`
- L1200: `fn light_dark_preview_and_prefs_paint_distinct_surfaces() {`

### `crates/swiftui/src/compat_syms.rs` (21 functions)

- L13: `extern "C" fn ret_zero() -> usize {`
- L16: `extern "C" fn ret_true() -> bool {`
- L19: `extern "C" fn ret_false() -> bool {`
- L22: `extern "C" fn ret_unit() {}`
- L23: `extern "C" fn ret_cgsize_zero() -> CgSize {`
- L26: `extern "C" fn ret_cgpoint_zero() -> CgPoint {`
- L29: `extern "C" fn ret_cgrect_zero() -> CgRect {`
- L61: `extern "C" fn passthrough_self(val: SwiftUiViewHandle) -> SwiftUiViewHandle {`
- L65: `extern "C" fn passthrough_ptr(p: *mut c_void) -> *mut c_void {`
- L69: `extern "C" fn color_from_ns_or_cg(_obj: *const c_void) -> *mut SwiftColor {`
- L73: `extern "C" fn color_to_cg(_ptr: *const c_void) -> *mut c_void {`
- L77: `extern "C" fn alloc_small_box() -> *mut c_void {`
- L82: `extern "C" fn eq_bytes_default(a: *const u8, b: *const u8) -> bool {`
- L86: `extern "C" fn drop_proposal_init(op: u8) -> u8 {`
- L90: `extern "C" fn scene_builder_block(scene: *mut c_void) -> *mut c_void {`
- L94: `extern "C" fn task_modifier_noop() -> usize {`
- L98: `extern "C" fn representable_env() -> *mut c_void {`
- L102: `extern "C" fn stroke_style_init() -> usize {`
- L106: `extern "C" fn corner_radii_init(tl: f64, tr: f64, bl: f64, br: f64) -> CornerRadii {`
- L122: `pub fn resolve_compat_symbol(normalized: &str) -> Option<usize> {`
- L251: `fn resolves_representable_and_view_modifiers() {`

### `crates/swiftui/src/dynamic.rs` (47 functions)

- L22: `fn redraw_listeners() -> &'static Mutex<Vec<RedrawListener>> {`
- L29: `pub fn register_redraw_listener(cb: RedrawListener) {`
- L36: `pub fn notify_state_changed() {`
- L51: `fn state_store() -> &'static Mutex<HashMap<u64, StateSlot>> {`
- L58: `pub fn alloc_state_slot(initial: &[u8]) -> u64 {`
- L74: `pub fn read_state_slot(id: u64) -> Option<Vec<u8>> {`
- L82: `pub fn write_state_slot(id: u64, bytes: &[u8]) {`
- L118: `fn default() -> Self {`
- L133: `fn env_store() -> &'static Mutex<EnvironmentValues> {`
- L138: `pub fn with_env<R, F: FnOnce(&EnvironmentValues) -> R>(f: F) -> R {`
- L143: `pub fn with_env_mut<R, F: FnOnce(&mut EnvironmentValues) -> R>(f: F) -> R {`
- L169: `fn value_size(type_md: *const c_void) -> usize {`
- L186: `extern "C" fn env_ma(_req: usize) -> MetadataResponse {`
- L193: `extern "C" fn env_init() -> *mut c_void {`
- L197: `extern "C" fn env_get_scene_phase() -> u8 {`
- L200: `extern "C" fn env_set_scene_phase(v: u8) {`
- L203: `extern "C" fn env_get_image_scale() -> u8 {`
- L206: `extern "C" fn env_set_image_scale(v: u8) {`
- L209: `extern "C" fn env_get_control_size() -> u8 {`
- L212: `extern "C" fn env_set_control_size(v: u8) {`
- L215: `extern "C" fn env_get_trunc_mode() -> u8 {`
- L218: `extern "C" fn env_set_trunc_mode(v: u8) {`
- L221: `extern "C" fn env_get_layout_dir() -> u8 {`
- L224: `extern "C" fn env_set_layout_dir(v: u8) {`
- L227: `extern "C" fn env_get_is_enabled() -> bool {`
- L230: `extern "C" fn env_set_is_enabled(v: bool) {`
- L241: `extern "C" fn state_init_wrapped(value_ptr: *const u8, type_md: *const c_void) -> StateHandle {`
- L261: `extern "C" fn state_get_wrapped_impl(`
- L282: `extern "C" fn state_get_wrapped() {`
- L293: `extern "C" fn state_set_wrapped_impl(`
- L313: `extern "C" fn state_set_wrapped() {`
- L321: `extern "C" fn focus_state_bool_init() -> StateHandle {`
- L326: `extern "C" fn state_projected_binding_impl(self_ptr: *const StateHandle) -> StateHandle {`
- L334: `extern "C" fn state_projected_binding() {`
- L342: `extern "C" fn env_get_font() -> u64 {`
- L345: `extern "C" fn env_set_font(v: u64) {`
- L351: `extern "C" fn env_get_line_limit() -> isize {`
- L354: `extern "C" fn env_set_line_limit(v: isize) {`
- L357: `extern "C" fn env_get_dismiss() -> usize {`
- L360: `extern "C" fn env_subscript_get(key_md: usize) -> usize {`
- L368: `extern "C" fn env_subscript_set(val: u8, key_md: usize) {`
- L373: `extern "C" fn binding_init_get_set(`
- L382: `extern "C" fn bindable_passthrough(obj: *mut c_void) -> *mut c_void {`
- L385: `extern "C" fn env_observable_init(md: *const c_void) -> *const c_void {`
- L391: `pub fn resolve_dynamic_symbol(normalized: &str) -> Option<usize> {`
- L493: `fn state_slot_notifies_on_mutation() {`
- L506: `fn environment_values_round_trip() {`

### `crates/swiftui/src/engine.rs` (9 functions)

- L27: `fn find_macho_header_near(addr: usize) -> Option<usize> {`
- L46: `fn find_section_in_macho(header: usize, target_sect: &str) -> Option<(usize, usize)> {`
- L94: `fn read_rel_i32(field_addr: usize) -> usize {`
- L103: `fn read_descriptor_name(desc: usize) -> String {`
- L115: `pub fn discover_view_from_metadata(type_md: usize) -> Option<DiscoveredView> {`
- L177: `pub fn discover_all_views_near(type_md: usize) -> Vec<DiscoveredView> {`
- L240: `unsafe extern "C" fn call_swift_body_thunk(`
- L267: `pub unsafe fn evaluate_view_body(`
- L292: `fn discover_rejects_null_and_unaligned_pointers() {`

### `crates/swiftui/src/lib.rs` (13 functions)

- L65: `pub fn to_argb_u32(self) -> u32 {`
- L157: `pub fn measure(&self) -> (f64, f64) {`
- L224: `pub fn paint(&self, fb: &mut Framebuffer, bounds: LayoutRect) {`
- L438: `fn fill_rect(fb: &mut Framebuffer, r: LayoutRect, argb: u32) {`
- L463: `fn observation_state() -> &'static Mutex<ObservationState> {`
- L470: `pub fn observation_register_listener(obj: usize, key_path: usize, cb: ObserverCb) {`
- L477: `pub fn observation_notify_change(obj: usize, key_path: usize) -> usize {`
- L490: `extern "C" fn obs_registrar_init() -> u64 {`
- L494: `extern "C" fn obs_registrar_noop() {}`
- L496: `extern "C" fn obs_registrar_did_set(obj: usize, key_path: usize) {`
- L502: `pub fn resolve_swiftui_symbol(symbol_name: &str) -> Option<usize> {`
- L532: `fn view_layout_and_background_paint_work() {`
- L576: `fn observation_registrar_fires_listeners_once() {`

### `crates/swiftui/src/metadata.rs` (3 functions)

- L348: `pub fn resolve_metadata_symbol(normalized: &str) -> Option<usize> {`
- L401: `fn modified_content_metadata_has_nonzero_modifier_offset() {`
- L411: `fn resolves_core_swiftui_container_metadata() {`

### `crates/swiftui/src/render.rs` (9 functions)

- L20: `fn system_font_bytes() -> Option<&'static [u8]> {`
- L36: `fn system_font() -> Option<FontRef<'static>> {`
- L42: `pub fn blend_pixel_u32(dst: u32, r: u8, g: u8, b: u8, alpha: u8) -> u32 {`
- L60: `fn color_parts(c: SwiftColor) -> (u8, u8, u8, u8) {`
- L70: `pub fn fill_rect_alpha(fb: &mut Framebuffer, r: LayoutRect, color: SwiftColor) {`
- L91: `pub fn fill_rounded_rect(fb: &mut Framebuffer, r: LayoutRect, radius: f64, color: SwiftColor) {`
- L129: `pub fn stroke_rounded_rect(`
- L176: `pub fn measure_text(text: &str, font_size: f64) -> f64 {`
- L196: `pub fn draw_text(`

### `crates/swiftui/src/styles.rs` (65 functions)

- L52: `fn key_store() -> &'static Mutex<HashMap<u64, String>> {`
- L59: `pub fn intern_localized_key(value: String) -> (u64, u64) {`
- L69: `pub fn decode_localized_key(a: u64, b: u64) -> String {`
- L84: `extern "C" fn lsk_from_string_literal(a: u64, b: u64) -> SwiftString {`
- L96: `extern "C" fn lsk_interp_init(_literal_cap: isize, _interp_count: isize) -> SwiftString {`
- L104: `extern "C" fn lsk_interp_append_literal(a: u64, b: u64, self_ptr: *mut SwiftString) {`
- L121: `extern "C" fn lsk_interp_append_literal_thunk() {`
- L129: `extern "C" fn lsk_from_interpolation(a: u64, b: u64) -> SwiftString {`
- L150: `extern "C" fn color_gray() -> *const SwiftColor {`
- L153: `extern "C" fn color_orange() -> *const SwiftColor {`
- L156: `extern "C" fn color_with_opacity(alpha: f64) -> *mut SwiftColor {`
- L161: `extern "C" fn color_gray_white_opacity(_space: u8, white: f64, opacity: f64) -> *mut SwiftColor {`
- L172: `extern "C" fn font_body() -> u64 {`
- L175: `extern "C" fn font_headline() -> u64 {`
- L178: `extern "C" fn font_caption() -> u64 {`
- L181: `extern "C" fn font_bold(packed: u64) -> u64 {`
- L185: `extern "C" fn font_italic(packed: u64) -> u64 {`
- L189: `extern "C" fn font_system(size: f64, weight: u8, _design: u8) -> u64 {`
- L197: `extern "C" fn font_weight_regular() -> u8 {`
- L202: `extern "C" fn edge_top() -> u8 {`
- L205: `extern "C" fn edge_leading() -> u8 {`
- L208: `extern "C" fn edge_bottom() -> u8 {`
- L211: `extern "C" fn edge_trailing() -> u8 {`
- L214: `extern "C" fn axis_vertical() -> u8 {`
- L217: `extern "C" fn material_thin() -> u8 {`
- L220: `extern "C" fn material_regular() -> u8 {`
- L242: `extern "C" fn key_press_down() -> u64 {`
- L245: `extern "C" fn key_press_repeat() -> u64 {`
- L248: `extern "C" fn event_mod_raw(raw: isize) -> isize {`
- L251: `extern "C" fn key_equiv_char(ch: u32) -> u32 {`
- L254: `extern "C" fn text_date_style_date() -> u8 {`
- L257: `extern "C" fn text_date_style_time() -> u8 {`
- L260: `extern "C" fn text_line_style_single() -> u8 {`
- L263: `extern "C" fn symbol_mode_multicolor() -> u8 {`
- L266: `extern "C" fn content_margin_scroll_ind() -> u8 {`
- L269: `extern "C" fn shape_style_secondary() -> *const SwiftColor {`
- L272: `extern "C" fn a11y_trait_button() -> u64 {`
- L275: `extern "C" fn a11y_trait_selected() -> u64 {`
- L278: `extern "C" fn a11y_child_ignore() -> u8 {`
- L281: `extern "C" fn a11y_child_contain() -> u8 {`
- L284: `extern "C" fn a11y_action_default() -> u8 {`
- L287: `extern "C" fn coord_space_local() -> u8 {`
- L290: `extern "C" fn coord_space_global() -> u8 {`
- L293: `extern "C" fn anim_criteria_removed() -> u8 {`
- L296: `extern "C" fn kbd_shortcut_cancel() -> u32 {`
- L299: `extern "C" fn kbd_shortcut_loc_custom() -> u8 {`
- L302: `extern "C" fn color_accent_global() -> *const SwiftColor {`
- L321: `extern "C" fn align_center() -> AlignPair {`
- L324: `extern "C" fn align_top() -> AlignPair {`
- L327: `extern "C" fn align_leading() -> AlignPair {`
- L330: `extern "C" fn align_trailing() -> AlignPair {`
- L333: `extern "C" fn align_top_leading() -> AlignPair {`
- L336: `extern "C" fn unit_point_center() -> UnitPoint {`
- L339: `extern "C" fn key_end() -> u32 {`
- L342: `extern "C" fn key_home() -> u32 {`
- L345: `extern "C" fn key_page_up() -> u32 {`
- L348: `extern "C" fn key_page_down() -> u32 {`
- L351: `extern "C" fn key_delete_forward() -> u32 {`
- L354: `extern "C" fn submit_triggers_text() -> u64 {`
- L357: `extern "C" fn drag_config_passthrough() -> usize {`
- L360: `extern "C" fn anim_default() -> f64 {`
- L363: `extern "C" fn anim_speed(speed: f64) -> f64 {`
- L374: `pub fn resolve_style_symbol(normalized: &str) -> Option<usize> {`
- L520: `fn localized_string_key_round_trips_literal_and_append() {`
- L539: `fn font_modifiers_preserve_size_and_style() {`

### `crates/swiftui/src/symbols.rs` (26 functions)

- L32: `unsafe fn send0_id(receiver: Id, sel: Sel) -> Id {`
- L45: `unsafe fn send1_id(receiver: Id, sel: Sel, arg: Id) {`
- L124: `extern "C" fn swiftui_edge_insets_all(v: f64) -> EdgeInsets {`
- L133: `extern "C" fn swiftui_scene_phase_eq(a: u8, b: u8) -> bool {`
- L137: `extern "C" fn swiftui_app_delegate_adaptor_init(delegate_meta: *const c_void) -> *mut c_void {`
- L145: `extern "C" fn swiftui_app_main() {`
- L203: `fn save_store(&self, store: &ClipboardStore) {`
- L209: `fn flash(&self, msg: impl Into<String>) {`
- L215: `fn active_flash(&self) -> Option<String> {`
- L226: `fn sync_clipboard_history(&self) -> bool {`
- L245: `fn copy_filtered_index(&self, visible_idx: usize) -> bool {`
- L269: `fn toggle_pin_selected(&self) -> bool {`
- L295: `fn delete_selected(&self) -> bool {`
- L316: `fn ensure_selected_visible(&self, sel: usize, total: usize) {`
- L341: `fn needs_redraw(&self) -> bool {`
- L348: `fn paint(&self, fb: &mut Framebuffer) {`
- L408: `fn on_click(&self, x: f64, y: f64) -> bool {`
- L513: `fn on_key_down(&self, key_code: u16, chars: &str, modifier_flags: u64) -> bool {`
- L639: `fn on_scroll(&self, delta_y: f64) -> bool {`
- L663: `extern "C" fn swiftui_nshosting_view_init_impl(`
- L791: `extern "C" fn swiftui_nshosting_view_init() {`
- L799: `extern "C" fn swiftui_nshosting_controller_init() -> Id {`
- L812: `extern "C" fn swiftui_nscolor_from_color() -> Id {`
- L821: `extern "C" fn swiftui_zero() -> usize {`
- L825: `extern "C" fn swiftui_alloc_box() -> *mut c_void {`
- L832: `pub fn resolve_swiftui_framework_symbol(normalized: &str) -> Option<usize> {`

### `crates/swiftui/src/trace.rs` (3 functions)

- L8: `fn enabled() -> bool {`
- L13: `fn seen_fallbacks() -> &'static Mutex<HashSet<String>> {`
- L20: `pub fn record_fallback(symbol: &str) {`

## `syscall`

### `crates/syscall/src/lib.rs` (12 functions)

- L83: `pub fn install(guest_start: usize, guest_len: usize) -> Result<Self, SyscallError> {`
- L90: `pub fn install_ranges(ranges: &[(usize, usize)]) -> Result<Self, SyscallError> {`
- L157: `pub fn install_ranges(_ranges: &[(usize, usize)]) -> Result<Self, SyscallError> {`
- L166: `fn drop(&mut self) {`
- L183: `fn is_rip_in_guest(rip: usize) -> bool {`
- L198: `extern "C" fn sigsys_handler(`
- L264: `fn dispatch_darwin_syscall(class: SyscallClass, nr: u32, args: [u64; 6]) -> (u64, bool) {`
- L280: `fn dispatch_unix_syscall(nr: u32, args: [u64; 6]) -> (u64, bool) {`
- L333: `fn dispatch_machdep_syscall(nr: u32, args: [u64; 6]) -> (u64, bool) {`
- L353: `fn forward_linux_syscall(`
- L384: `fn write_stderr_diag(msg: &[u8]) {`
- L396: `fn decodes_darwin_syscall_classes() {`

## `window`

### `crates/window/src/lib.rs` (13 functions)

- L50: `fn default() -> Self {`
- L118: `fn modifiers_to_mac_flags(mods: ModifiersState) -> u64 {`
- L136: `fn key_code_to_mac(physical: PhysicalKey) -> u16 {`
- L245: `fn logical_key_to_chars(key: &Key, text: Option<&str>) -> String {`
- L303: `fn parse_test_events() -> Vec<ScheduledEvent> {`
- L355: `fn resumed(&mut self, event_loop: &ActiveEventLoop) {`
- L440: `fn window_event(`
- L623: `fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {`
- L676: `pub fn detect_display_backend() -> Option<DisplayBackend> {`
- L688: `pub fn run_window(`
- L706: `pub fn run_window_interactive(`
- L740: `fn window_spec_defaults_are_sane() {`
- L748: `fn maps_common_mac_key_codes() {`
