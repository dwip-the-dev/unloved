use super::*;

// ---- NSApplication ----

pub(crate) extern "C" fn nsapp_shared(cls: Id, _cmd: Sel) -> Id {
    if let Ok(mut st) = state().lock() {
        if st.ns_app == 0 {
            let obj = objc_alloc_instance(cls.cast());
            st.ns_app = obj as usize;
            unsafe { NS_APP = st.ns_app };
        }
        return st.ns_app as Id;
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsapp_set_delegate(_this: Id, _cmd: Sel, delegate: Id) {
    if let Ok(mut st) = state().lock() {
        st.delegate = delegate as usize;
    }
}

pub(crate) extern "C" fn nsapp_delegate(_this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .map(|st| st.delegate as Id)
        .unwrap_or(ptr::null_mut())
}

pub(crate) extern "C" fn nsapp_set_activation_policy(_this: Id, _cmd: Sel, _policy: isize) -> bool {
    true
}

pub(crate) extern "C" fn nsapp_activate(_this: Id, _cmd: Sel, _flag: bool) {}

pub(crate) fn notify_app_delegate_launch(this: Id, delegate_ptr: Id) {
    if delegate_ptr.is_null() {
        return;
    }
    let send1: extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let send1_bool: extern "C" fn(Id, Sel, Id) -> bool =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let will_sel = sel_register_name(c"applicationWillFinishLaunching:".as_ptr());
    let did_sel = sel_register_name(c"applicationDidFinishLaunching:".as_ptr());
    if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, will_sel) != 0 {
        send1(delegate_ptr, will_sel, this);
    }
    // Post didFinishRestoringWindowsNotification before applicationDidFinishLaunching:
    // so controllers observing window restoration are ready for launch actions.
    let nc_cls = unsafe { unloved_objc::objc_get_class(c"NSNotificationCenter".as_ptr()) };
    if !nc_cls.is_null() {
        let dc_sel = sel_register_name(c"defaultCenter".as_ptr());
        let send0: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let nc = send0(nc_cls.cast(), dc_sel);
        if !nc.is_null() {
            let post_sel = sel_register_name(c"postNotificationName:object:".as_ptr());
            let send_post: extern "C" fn(Id, Sel, Id, Id) =
                unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
            let n = unloved_corefoundation::cfstring_from_str(
                "NSApplicationDidFinishRestoringWindowsNotification",
            );
            send_post(nc, post_sel, n.cast_mut().cast(), this);
        }
    }
    if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, did_sel) != 0 {
        send1(delegate_ptr, did_sel, this);
    }
    let launch_files = crate::take_launch_files();
    if !launch_files.is_empty() {
        let mut url_ptrs: Vec<*const std::ffi::c_void> = Vec::with_capacity(launch_files.len());
        for f in &launch_files {
            let cf_path = unloved_corefoundation::cfstring_from_str(f);
            let url = unloved_corefoundation::cf_url_create_with_file_system_path(
                ptr::null(),
                cf_path,
                0,
                0,
            );
            unloved_corefoundation::cf_release(cf_path.cast());
            if !url.is_null() {
                url_ptrs.push(url.cast());
            }
        }
        if !url_ptrs.is_empty() {
            let arr = unsafe {
                unloved_corefoundation::cf_array_create(
                    ptr::null(),
                    url_ptrs.as_ptr(),
                    url_ptrs.len() as isize,
                    ptr::null(),
                )
            };
            let open_urls_sel = sel_register_name(c"application:openURLs:".as_ptr());
            let open_files_sel = sel_register_name(c"application:openFiles:".as_ptr());
            let mut dispatched_open = false;
            if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, open_urls_sel) != 0 {
                let send2: extern "C" fn(Id, Sel, Id, Id) =
                    unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
                info!("Dispatching application:openURLs: for {:?}", launch_files);
                send2(delegate_ptr, open_urls_sel, this, arr.cast_mut().cast());
                dispatched_open = true;
            } else if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, open_files_sel) != 0 {
                let mut str_ptrs: Vec<*const std::ffi::c_void> =
                    Vec::with_capacity(launch_files.len());
                for f in &launch_files {
                    str_ptrs.push(unloved_corefoundation::cfstring_from_str(f).cast());
                }
                let files_arr = unsafe {
                    unloved_corefoundation::cf_array_create(
                        ptr::null(),
                        str_ptrs.as_ptr(),
                        str_ptrs.len() as isize,
                        ptr::null(),
                    )
                };
                let send2: extern "C" fn(Id, Sel, Id, Id) =
                    unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
                info!("Dispatching application:openFiles: for {:?}", launch_files);
                send2(
                    delegate_ptr,
                    open_files_sel,
                    this,
                    files_arr.cast_mut().cast(),
                );
                unloved_corefoundation::cf_release(files_arr.cast());
                for s in str_ptrs {
                    unloved_corefoundation::cf_release(s);
                }
                dispatched_open = true;
            }
            let has_visible_window = state()
                .lock()
                .ok()
                .map(|st| st.window_data.values().any(|w| w.visible))
                .unwrap_or(false);
            if !dispatched_open || !has_visible_window {
                // Standard AppKit fallback when the delegate defers opening onto an
                // async Task/TaskGroup or does not implement openURLs:/openFiles:.
                let dc_cls =
                    unsafe { unloved_objc::objc_get_class(c"NSDocumentController".as_ptr()) };
                if !dc_cls.is_null() {
                    let send0: extern "C" fn(Id, Sel) -> Id =
                        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
                    let dc = send0(
                        dc_cls.cast(),
                        sel_register_name(c"sharedDocumentController".as_ptr()),
                    );
                    let open_sel = sel_register_name(
                        c"openDocumentWithContentsOfURL:display:completionHandler:".as_ptr(),
                    );
                    if !dc.is_null() && unloved_objc::objc_lookup_imp_quiet(dc, open_sel) != 0 {
                        let send_open: extern "C" fn(Id, Sel, Id, bool, Id) = unsafe {
                            std::mem::transmute(unloved_objc_msgSend as *const () as usize)
                        };
                        for &u in &url_ptrs {
                            info!(
                                "Opening launch file via NSDocumentController: {:?}",
                                launch_files
                            );
                            send_open(dc, open_sel, u.cast_mut().cast(), true, ptr::null_mut());
                        }
                        let opened_visible = state()
                            .lock()
                            .ok()
                            .map(|st| st.window_data.values().any(|w| w.visible))
                            .unwrap_or(false);
                        if !opened_visible {
                            // If a Swift async override returned without opening synchronously,
                            // invoke NSDocumentController's base synchronous open implementation.
                            for &u in &url_ptrs {
                                info!(
                                    "Opening launch file via base NSDocumentController: {:?}",
                                    launch_files
                                );
                                crate::quartzcore::open_document_with_url(
                                    dc,
                                    u.cast_mut().cast(),
                                    true,
                                );
                            }
                        }
                    }
                }
            }
            unloved_corefoundation::cf_release(arr.cast());
            for u in url_ptrs {
                unloved_corefoundation::cf_release(u);
            }
        }
    } else {
        let should_untitled = sel_register_name(c"applicationShouldOpenUntitledFile:".as_ptr());
        if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, should_untitled) != 0 {
            let ok = send1_bool(delegate_ptr, should_untitled, this);
            if ok {
                let open_untitled = sel_register_name(c"applicationOpenUntitledFile:".as_ptr());
                if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, open_untitled) != 0 {
                    let _ = send1_bool(delegate_ptr, open_untitled, this);
                }
            }
        }
    }
    let did_active = sel_register_name(c"applicationDidBecomeActive:".as_ptr());
    if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, did_active) != 0 {
        send1(delegate_ptr, did_active, this);
    }
    if !nc_cls.is_null() {
        let dc_sel = sel_register_name(c"defaultCenter".as_ptr());
        let send0: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let nc = send0(nc_cls.cast(), dc_sel);
        if !nc.is_null() {
            let post_sel = sel_register_name(c"postNotificationName:object:".as_ptr());
            let send_post: extern "C" fn(Id, Sel, Id, Id) =
                unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
            let n = unloved_corefoundation::cfstring_from_str(
                "NSApplicationDidBecomeActiveNotification",
            );
            send_post(nc, post_sel, n.cast_mut().cast(), this);
        }
    }
}

pub(crate) extern "C" fn nsapp_run(this: Id, _cmd: Sel) {
    // Notify delegate `applicationWillFinishLaunching:` & `applicationDidFinishLaunching:`
    // before snapshotting the active window and content view.
    let delegate_ptr = state()
        .lock()
        .map(|st| st.delegate as Id)
        .unwrap_or(ptr::null_mut());
    notify_app_delegate_launch(this, delegate_ptr);

    let (win_id, spec, content_view, auto_close) = if let Ok(st) = state().lock() {
        let win_id = st
            .windows
            .iter()
            .rev()
            .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
            .or_else(|| st.windows.first())
            .copied();

        let (spec, content_view) = win_id
            .and_then(|id| st.window_data.get(&id))
            .map(|w| {
                let title = if w.title.is_empty() || w.title == "Unloved Window" {
                    st.bundle_title
                        .clone()
                        .unwrap_or_else(|| "Unloved Window".to_string())
                } else {
                    w.title.clone()
                };
                let w_val = if w.frame.size.width <= 1.0 {
                    900.0
                } else {
                    w.frame.size.width.max(100.0)
                };
                let h_val = if w.frame.size.height <= 1.0 {
                    600.0
                } else {
                    w.frame.size.height.max(100.0)
                };
                (
                    WindowSpec {
                        title,
                        width: w_val as u32,
                        height: h_val as u32,
                        resizable: true,
                    },
                    w.content_view,
                )
            })
            .unwrap_or_else(|| {
                let mut spec = WindowSpec::default();
                if let Some(ref bt) = st.bundle_title {
                    spec.title = bt.clone();
                }
                (spec, 0)
            });

        (
            win_id.unwrap_or(0),
            spec,
            content_view,
            st.auto_close_frames.or_else(|| {
                std::env::var("UNLOVED_MAX_FRAMES")
                    .ok()
                    .and_then(|v| v.parse().ok())
            }),
        )
    } else {
        (0, WindowSpec::default(), 0, None)
    };

    if detect_display_backend().is_none() {
        warn!("No Wayland or X11 display detected ($WAYLAND_DISPLAY / $DISPLAY unset); skipping GUI event loop");
        return;
    }

    let draw_sel = sel_register_name(c"drawRect:".as_ptr());
    let draw_fn: extern "C" fn(Id, Sel, CGRect) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

    let dump_frame_path = std::env::var_os("UNLOVED_DUMP_FRAME").map(std::path::PathBuf::from);
    let mut dumped_blank = false;
    let mut metal_frames_seen: u32 = 0;
    let mut last_metal_gen: u64 = 0;
    let mut logged_metal_frame = false;
    let mut last_frame: Option<unloved_metal::image::PresentedFrame> = None;
    let win_height_init = f64::from(spec.height);

    // Shared input state updated on each desktop event.
    let mut cursor_x = 0.0f64;
    let mut cursor_y = win_height_init;
    let mut modifier_flags = 0u64;
    let mut left_down = false;
    let mut right_down = false;
    let mut other_down = false;
    let win_height_shared =
        std::sync::Arc::new(std::sync::atomic::AtomicU64::new(win_height_init.to_bits()));
    let win_height_render = std::sync::Arc::clone(&win_height_shared);
    let win_width_shared = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(
        f64::from(spec.width).to_bits(),
    ));
    let win_width_render = std::sync::Arc::clone(&win_width_shared);

    let initial_title = spec.title.clone();
    let on_render: unloved_window::InteractiveRenderCallback = Box::new(
        move |fb, force_present| {
            let fb_w = fb.width() as f64;
            let fb_h = fb.height() as f64;
            win_width_render.store(fb_w.to_bits(), std::sync::atomic::Ordering::Relaxed);
            win_height_render.store(fb_h.to_bits(), std::sync::atomic::Ordering::Relaxed);
            let (active_win, active_content, active_title, cur_delegate) = state()
                .lock()
                .ok()
                .map(|st| {
                    let vis = st
                        .windows
                        .iter()
                        .rev()
                        .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
                        .copied()
                        .unwrap_or(0);
                    let cv = if vis != 0 {
                        st.window_data
                            .get(&vis)
                            .map(|w| w.content_view)
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    let title = st.bundle_title.clone().unwrap_or_else(|| {
                        initial_title
                            .strip_suffix(" Setup")
                            .unwrap_or(&initial_title)
                            .to_string()
                    });
                    (vis, cv, title, st.delegate)
                })
                .unwrap_or((0, 0, initial_title.clone(), 0));
            let active_win_id = if active_win != 0 { active_win } else { win_id };
            // Keep the guest window and root content view frame synchronized with the
            // actual Linux surface size so AppKit hit-testing and Y-flipping match pixels.
            if active_content != 0 {
                let needs_resize = state().lock().ok().is_none_or(|st| {
                    st.view_data.get(&active_content).is_none_or(|v| {
                        (v.frame.size.width - fb_w).abs() > 0.5
                            || (v.frame.size.height - fb_h).abs() > 0.5
                    })
                });
                if needs_resize {
                    info!(
                        "Syncing root content_view {:#x} frame to {}x{}",
                        active_content, fb_w, fb_h
                    );
                    if let Ok(mut st) = state().lock() {
                        if let Some(w) = st.window_data.get_mut(&active_win_id) {
                            w.frame.size = CGSize {
                                width: fb_w,
                                height: fb_h,
                            };
                        }
                    }
                    propagate_view_frame(
                        active_content,
                        CGRect {
                            origin: CGPoint { x: 0.0, y: 0.0 },
                            size: CGSize {
                                width: fb_w,
                                height: fb_h,
                            },
                        },
                        true,
                    );
                }
            }
            flutter_runloop::flush_pending_tasks();
            unloved_corefoundation::runloop::pump_main_runloop();
            let mut got_new_metal = false;
            if let Some(frame) =
                unloved_metal::layer::take_presented_frame_if_newer(&mut last_metal_gen)
            {
                if !logged_metal_frame {
                    info!(
                        "Received presented Metal frame {}x{} ({} bytes)",
                        frame.width,
                        frame.height,
                        frame.rgba.len()
                    );
                    logged_metal_frame = true;
                }
                last_frame = Some(frame);
                got_new_metal = true;
                metal_frames_seen = metal_frames_seen.saturating_add(1);
            }
            let host_adapter = hosting::get_hosting_view_adapter(content_view);
            let host_dirty = host_adapter.as_ref().is_some_and(|a| a.needs_redraw());
            let appkit_dirty =
                host_adapter.is_none() && last_frame.is_none() && view_renderer::take_dirty();
            // Only copy the framebuffer and run drawRect: when a new frame arrived,
            // a hosting view requested a repaint, native AppKit controls changed,
            // or the host surface resized.
            if !got_new_metal && !force_present && !host_dirty && !appkit_dirty {
                return false;
            }
            if let Some(ref frame) = last_frame {
                let frame_w = frame.width.max(1);
                let frame_h = frame.height.max(1);
                let needed = frame_w.saturating_mul(frame_h).saturating_mul(4);
                if frame.rgba.len() < needed {
                    warn!(
                        "Ignoring invalid Metal PresentedFrame {}x{} ({} bytes, expected {})",
                        frame.width,
                        frame.height,
                        frame.rgba.len(),
                        needed
                    );
                    fb.clear(RgbaColor {
                        r: 245,
                        g: 246,
                        b: 250,
                        a: 255,
                    });
                } else {
                    let w = fb.width().min(frame_w);
                    let h = fb.height().min(frame_h);
                    let fb_width = fb.width();
                    let src = &frame.rgba;
                    let src_stride = frame_w * 4;
                    let dst = fb.pixels_mut();
                    for y in 0..h {
                        let row_src = &src[y * src_stride..y * src_stride + w * 4];
                        let row_dst = &mut dst[y * fb_width..y * fb_width + w];
                        for (px_dst, px_src) in row_dst.iter_mut().zip(row_src.chunks_exact(4)) {
                            *px_dst = (u32::from(px_src[0]) << 16)
                                | (u32::from(px_src[1]) << 8)
                                | u32::from(px_src[2]);
                        }
                    }
                }
            } else {
                fb.clear(RgbaColor {
                    r: 245,
                    g: 246,
                    b: 250,
                    a: 255,
                });
            }
            if content_view != 0 && std::env::var_os("UNLOVED_DUMP_VIEW_TREE").is_some() {
                if let Ok(st) = state().lock() {
                    info!("View tree root={content_view:#x}:");
                    for (&id, v) in st.view_data.iter() {
                        let cls = unloved_objc::object_get_class(id as Id);
                        let name = if cls.is_null() {
                            "?".to_string()
                        } else {
                            unsafe { std::ffi::CStr::from_ptr(unloved_objc::class_get_name(cls)) }
                                .to_string_lossy()
                                .into_owned()
                        };
                        info!(
                            "  view {id:#x} {name} frame=({:.0},{:.0},{:.0},{:.0}) subs={:?} layer={:#x} wants_layer={} {}",
                            v.frame.origin.x, v.frame.origin.y, v.frame.size.width,
                            v.frame.size.height, v.subviews, v.layer, v.wants_layer,
                            view_renderer::describe_props(id)
                        );
                    }
                    for (&id, w) in st.window_data.iter() {
                        info!(
                            "  window {id:#x} '{}' content={:#x} visible={}",
                            w.title, w.content_view, w.visible
                        );
                    }
                }
            }
            if let Some(ref adapter) = host_adapter {
                adapter.paint(fb);
            } else if last_frame.is_none() {
                view_renderer::paint_view_tree(
                    active_content,
                    &active_title,
                    cur_delegate,
                    fb,
                    &|id| {
                        state().lock().ok().and_then(|st| {
                            st.view_data.get(&id).map(|v| (v.frame, v.subviews.clone()))
                        })
                    },
                );
                if active_content != 0 {
                    let mut cg_ctx = CGContext::from_borrowed_framebuffer(fb);
                    set_current_cg_context(&raw mut cg_ctx);
                    let rect = CGRect {
                        origin: CGPoint { x: 0.0, y: 0.0 },
                        size: CGSize {
                            width: fb.width() as f64,
                            height: fb.height() as f64,
                        },
                    };
                    tracing::debug!("calling guest drawRect:");
                    draw_fn(active_content as Id, draw_sel, rect);
                    tracing::debug!("guest drawRect: returned");
                    set_current_cg_context(ptr::null_mut());
                }
            } else if content_view != 0 {
                let mut cg_ctx = CGContext::from_borrowed_framebuffer(fb);
                set_current_cg_context(&raw mut cg_ctx);
                let rect = CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: fb.width() as f64,
                        height: fb.height() as f64,
                    },
                };
                tracing::debug!("calling guest drawRect:");
                draw_fn(content_view as Id, draw_sel, rect);
                tracing::debug!("guest drawRect: returned");
                set_current_cg_context(ptr::null_mut());
            }
            if let Some(ref p) = dump_frame_path {
                let dump_every = std::env::var("UNLOVED_DUMP_EVERY")
                    .ok()
                    .and_then(|v| v.parse::<u32>().ok());
                let should_dump = (!dumped_blank && last_frame.is_none())
                    || (got_new_metal
                        && (matches!(metal_frames_seen, 1 | 2 | 3 | 5 | 10 | 20 | 40 | 80)
                            || dump_every.is_some_and(|n| n > 0 && metal_frames_seen % n == 0)));
                if should_dump {
                    if let Err(err) = fb.write_ppm(p) {
                        warn!("Failed to dump framebuffer to {}: {err}", p.display());
                    } else {
                        info!(
                            "Dumped framebuffer snapshot #{} to {}",
                            metal_frames_seen,
                            p.display()
                        );
                    }
                    if last_frame.is_none() {
                        dumped_blank = true;
                    }
                }
            }
            true
        },
    );

    let on_input: unloved_window::InputCallback = Box::new(move |ev| {
        let win_h = f64::from_bits(win_height_shared.load(std::sync::atomic::Ordering::Relaxed));
        let dispatch_event = |ev_type: usize,
                              sel_name: &std::ffi::CStr,
                              loc: CGPoint,
                              mod_flags: u64,
                              btn: isize,
                              click_count: isize,
                              dx: f64,
                              dy: f64,
                              precise: bool,
                              key_code: u16,
                              chars: String,
                              chars_no_mods: String,
                              repeat: bool,
                              is_key: bool| {
            let event = quartzcore::create_nsevent(quartzcore::EventState {
                event_type: ev_type,
                location_in_window: loc,
                window: win_id,
                window_number: 1,
                timestamp: quartzcore::ca_current_media_time(),
                modifier_flags: mod_flags,
                button_number: btn,
                click_count,
                scrolling_delta_x: dx,
                scrolling_delta_y: dy,
                has_precise_scrolling_deltas: precise,
                key_code,
                characters: chars,
                characters_ignoring_modifiers: chars_no_mods,
                is_a_repeat: repeat,
            });
            if event.is_null() {
                return;
            }
            let sel = sel_register_name(sel_name.as_ptr());
            let target = find_event_target(win_id, content_view, loc, is_key, sel);
            if target != 0 {
                // Ensure the target view and its immediate subviews match the window size if
                // left at a stale initial size (e.g. NIB 400x500 placeholder).
                if ev_type == 1 || ev_type == 5 || ev_type == 6 {
                    let win_w =
                        f64::from_bits(win_width_shared.load(std::sync::atomic::Ordering::Relaxed));
                    let cur_sz = state()
                        .lock()
                        .ok()
                        .and_then(|st| st.view_data.get(&target).map(|v| v.frame.size));
                    if cur_sz.is_some_and(|s| s.width < win_w - 1.0 || s.height < win_h - 1.0) {
                        tracing::debug!(
                            "Expanding stale target view {:#x} from {:?} to {}x{}",
                            target,
                            cur_sz,
                            win_w,
                            win_h
                        );
                        let full = CGRect {
                            origin: CGPoint { x: 0.0, y: 0.0 },
                            size: CGSize {
                                width: win_w,
                                height: win_h,
                            },
                        };
                        let subs: Vec<usize> = state()
                            .lock()
                            .ok()
                            .and_then(|st| st.view_data.get(&target).map(|v| v.subviews.clone()))
                            .unwrap_or_default();
                        propagate_view_frame(target, full, true);
                        for sub in subs {
                            let sub_sz = state()
                                .lock()
                                .ok()
                                .and_then(|st| st.view_data.get(&sub).map(|v| v.frame.size));
                            if sub_sz
                                .is_none_or(|s| s.width < win_w - 1.0 || s.height < win_h - 1.0)
                            {
                                propagate_view_frame(sub, full, true);
                            }
                        }
                    }
                }
                // Ensure the view receives focus on mouse clicks.
                if ev_type == 1 || ev_type == 3 || ev_type == 25 {
                    if let Ok(mut st) = state().lock() {
                        if let Some(w) = st.window_data.get_mut(&win_id) {
                            w.first_responder = target;
                        }
                    }
                }
                let imp = unloved_objc::objc_lookup_imp_quiet(target as Id, sel);
                if imp != 0 {
                    let f: extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(imp) };
                    f(target as Id, sel, event);
                }
            }
            unloved_objc::objc_release(event);
        };

        match ev {
            InputEvent::CursorMoved { x, y } => {
                cursor_x = x;
                cursor_y = (win_h - y).max(0.0);
                if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                    let _ = adapter.on_pointer_move(x, y);
                }
                quartzcore::set_mouse_location(cursor_x, cursor_y);
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                if left_down {
                    if hosting::get_hosting_view_adapter(content_view).is_none() {
                        let top_y = (win_h - cursor_y).max(0.0);
                        let _ = view_renderer::handle_drag(cursor_x, top_y);
                    }
                    dispatch_event(
                        6, // NSEventTypeLeftMouseDragged
                        c"mouseDragged:",
                        loc,
                        modifier_flags,
                        0,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else if right_down {
                    dispatch_event(
                        7, // NSEventTypeRightMouseDragged
                        c"rightMouseDragged:",
                        loc,
                        modifier_flags,
                        1,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else if other_down {
                    dispatch_event(
                        27, // NSEventTypeOtherMouseDragged
                        c"otherMouseDragged:",
                        loc,
                        modifier_flags,
                        2,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else {
                    dispatch_event(
                        5, // NSEventTypeMouseMoved
                        c"mouseMoved:",
                        loc,
                        modifier_flags,
                        0,
                        0,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                }
            }
            InputEvent::CursorEntered => {
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    8, // NSEventTypeMouseEntered
                    c"mouseEntered:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::CursorLeft => {
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    9, // NSEventTypeMouseExited
                    c"mouseExited:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::MouseButton {
                button,
                pressed,
                click_count,
            } => {
                if pressed && button == MouseButtonKind::Left {
                    let top_y = (win_h - cursor_y).max(0.0);
                    if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                        let _ = adapter.on_click(cursor_x, top_y);
                    } else {
                        let _ = view_renderer::handle_click_ext(
                            cursor_x,
                            top_y,
                            click_count.max(1) as u32,
                        );
                    }
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                let (ev_type, sel, btn_num) = match (button, pressed) {
                    (MouseButtonKind::Left, true) => {
                        left_down = true;
                        (1, c"mouseDown:", 0)
                    }
                    (MouseButtonKind::Left, false) => {
                        left_down = false;
                        (2, c"mouseUp:", 0)
                    }
                    (MouseButtonKind::Right, true) => {
                        right_down = true;
                        (3, c"rightMouseDown:", 1)
                    }
                    (MouseButtonKind::Right, false) => {
                        right_down = false;
                        (4, c"rightMouseUp:", 1)
                    }
                    (MouseButtonKind::Middle, true) => {
                        other_down = true;
                        (25, c"otherMouseDown:", 2)
                    }
                    (MouseButtonKind::Middle, false) => {
                        other_down = false;
                        (26, c"otherMouseUp:", 2)
                    }
                    (MouseButtonKind::Other(n), true) => {
                        other_down = true;
                        (25, c"otherMouseDown:", n as isize)
                    }
                    (MouseButtonKind::Other(n), false) => {
                        other_down = false;
                        (26, c"otherMouseUp:", n as isize)
                    }
                };
                dispatch_event(
                    ev_type,
                    sel,
                    loc,
                    modifier_flags,
                    btn_num,
                    click_count as isize,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::MouseWheel { dx, dy, precise } => {
                if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                    let _ = adapter.on_scroll(dy);
                } else {
                    let top_y = (win_h - cursor_y).max(0.0);
                    let _ = view_renderer::handle_scroll(cursor_x, top_y, dy);
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    22, // NSEventTypeScrollWheel
                    c"scrollWheel:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    dx,
                    dy,
                    precise,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::ModifiersChanged { flags } => {
                modifier_flags = flags;
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    12, // NSEventTypeFlagsChanged
                    c"flagsChanged:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    true,
                );
            }
            InputEvent::Key {
                key_code,
                chars,
                chars_no_mods,
                pressed,
                repeat,
            } => {
                if pressed && !repeat {
                    unloved_darwin::hotkey::dispatch_key(
                        i32::from(key_code),
                        unloved_darwin::hotkey::carbon_modifiers(modifier_flags),
                    );
                }
                if pressed {
                    if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                        let _ = adapter.on_key_down(key_code, &chars, modifier_flags);
                    } else if view_renderer::handle_key_down(
                        key_code,
                        &chars,
                        &chars_no_mods,
                        modifier_flags,
                    ) {
                        return;
                    }
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                let (ev_type, sel) = if pressed {
                    (10, c"keyDown:")
                } else {
                    (11, c"keyUp:")
                };
                dispatch_event(
                    ev_type,
                    sel,
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    key_code,
                    chars,
                    chars_no_mods,
                    repeat,
                    true,
                );
            }
        }
    });

    info!("Starting AppKit/winit event loop for '{}'", spec.title);
    let res = run_window_interactive(spec, auto_close, on_render, Some(on_input));

    if let Err(err) = res {
        warn!("Linux window event loop exited with error: {err}");
    }
}

pub(crate) extern "C" fn nsapp_set_services_provider(_this: Id, _cmd: Sel, _provider: Id) {}
pub(crate) extern "C" fn nsapp_set_application_icon_image(_this: Id, _cmd: Sel, _image: Id) {}
pub(crate) extern "C" fn nsdock_tile_noop(_this: Id, _cmd: Sel, _arg: Id) {}
pub(crate) extern "C" fn nsdock_tile_display(_this: Id, _cmd: Sel) {}
pub(crate) extern "C" fn nsdock_tile_badge_label(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}
pub(crate) extern "C" fn nsapp_dock_tile(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSDockTile".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    unloved_objc::objc_alloc_instance(cls)
}

static MAIN_MENU: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) extern "C" fn nsapp_main_menu(_this: Id, _cmd: Sel) -> Id {
    let existing = MAIN_MENU.load(std::sync::atomic::Ordering::Acquire);
    if existing != 0 {
        return existing as Id;
    }
    let cls = unsafe { unloved_objc::objc_get_class(c"NSMenu".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let menu = objc_alloc_instance(cls);
    let _ = MAIN_MENU.compare_exchange(
        0,
        menu as usize,
        std::sync::atomic::Ordering::AcqRel,
        std::sync::atomic::Ordering::Acquire,
    );
    MAIN_MENU.load(std::sync::atomic::Ordering::Acquire) as Id
}

pub(crate) extern "C" fn nsapp_set_main_menu(_this: Id, _cmd: Sel, menu: Id) {
    if !menu.is_null() {
        let _ = unloved_objc::objc_retain(menu);
    }
    MAIN_MENU.store(menu as usize, std::sync::atomic::Ordering::Release);
}

pub(crate) extern "C" fn nsapp_main_or_key_window(_this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.windows
                .iter()
                .rev()
                .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
                .or_else(|| st.windows.first())
                .copied()
        })
        .unwrap_or(0) as Id
}

pub(crate) extern "C" fn nsapp_windows(_this: Id, _cmd: Sel) -> Id {
    let wins: Vec<*const std::ffi::c_void> = state()
        .lock()
        .ok()
        .map(|st| {
            st.windows
                .iter()
                .map(|&w| w as *const std::ffi::c_void)
                .collect()
        })
        .unwrap_or_default();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            wins.as_ptr(),
            wins.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

pub(crate) extern "C" fn nsapp_terminate(_this: Id, _cmd: Sel, _sender: Id) {
    unloved_darwin::darwin_exit(0);
}

pub(crate) extern "C" fn nsapp_layout_direction(_this: Id, _cmd: Sel) -> isize {
    0 // NSUserInterfaceLayoutDirectionLeftToRight
}

extern "C" fn nsapp_effective_appearance(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSAppearance".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let name = unloved_corefoundation::cfstring_from_str("NSAppearanceNameAqua");
    let send1: extern "C" fn(Id, Sel, Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send1(
        cls.cast(),
        unloved_objc::sel_register_name(c"appearanceNamed:".as_ptr()),
        name.cast_mut().cast(),
    )
}

extern "C" fn nsapp_is_active(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn nsapp_noop_2(_this: Id, _cmd: Sel, _a: Id, _b: Id) {}

extern "C" fn nsapp_ordered_documents(_this: Id, _cmd: Sel) -> Id {
    let empty_arr = || unsafe {
        unloved_corefoundation::cf_array_create(
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
        )
        .cast_mut()
        .cast()
    };
    let dc_cls = unsafe { unloved_objc::objc_get_class(c"NSDocumentController".as_ptr()) };
    if dc_cls.is_null() {
        return empty_arr();
    }
    let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let dc = send0(
        dc_cls.cast(),
        unloved_objc::sel_register_name(c"sharedDocumentController".as_ptr()),
    );
    if dc.is_null() {
        return empty_arr();
    }
    send0(dc, unloved_objc::sel_register_name(c"documents".as_ptr()))
}

pub(crate) fn register_nsapplication() {
    register_native_class(
        "NSDockTile",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setBadgeLabel:", nsdock_tile_noop as *const () as usize),
            ("setContentView:", nsdock_tile_noop as *const () as usize),
            ("display", nsdock_tile_display as *const () as usize),
            ("badgeLabel", nsdock_tile_badge_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSApplication",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setDelegate:", nsapp_set_delegate as *const () as usize),
            ("delegate", nsapp_delegate as *const () as usize),
            ("mainMenu", nsapp_main_menu as *const () as usize),
            ("setMainMenu:", nsapp_set_main_menu as *const () as usize),
            (
                "userInterfaceLayoutDirection",
                nsapp_layout_direction as *const () as usize,
            ),
            (
                "effectiveAppearance",
                nsapp_effective_appearance as *const () as usize,
            ),
            ("setAppearance:", nswindow_noop as *const () as usize),
            (
                "unhideWithoutActivation",
                nswindow_noop as *const () as usize,
            ),
            ("mainWindow", nsapp_main_or_key_window as *const () as usize),
            ("keyWindow", nsapp_main_or_key_window as *const () as usize),
            ("windows", nsapp_windows as *const () as usize),
            (
                "orderedDocuments",
                nsapp_ordered_documents as *const () as usize,
            ),
            ("orderedWindows", nsapp_windows as *const () as usize),
            (
                "setActivationPolicy:",
                nsapp_set_activation_policy as *const () as usize,
            ),
            ("activationPolicy", nswindow_false as *const () as usize),
            ("isActive", nsapp_is_active as *const () as usize),
            (
                "registerServicesMenuSendTypes:returnTypes:",
                nsapp_noop_2 as *const () as usize,
            ),
            (
                "activateIgnoringOtherApps:",
                nsapp_activate as *const () as usize,
            ),
            ("run", nsapp_run as *const () as usize),
            (
                "setServicesProvider:",
                nsapp_set_services_provider as *const () as usize,
            ),
            (
                "setApplicationIconImage:",
                nsapp_set_application_icon_image as *const () as usize,
            ),
            ("dockTile", nsapp_dock_tile as *const () as usize),
            ("terminate:", nsapp_terminate as *const () as usize),
        ],
        &[("sharedApplication", nsapp_shared as *const () as usize)],
    );
}

/// Cocoa `NSApplicationMain(int argc, const char *argv[])`.
pub extern "C" fn appkit_nsapplication_main(_argc: c_int, _argv: *const *const c_char) -> c_int {
    ensure_appkit_initialized();
    let cls = unsafe { unloved_objc::objc_get_class(c"NSApplication".as_ptr()) };
    let app = nsapp_shared(cls.cast(), ptr::null());
    if let Some(bundle_title) = nib_loader::load_main_nib_if_present(app) {
        if let Ok(mut st) = state().lock() {
            if let Some(first_win) = st.windows.first().copied() {
                if let Some(w) = st.window_data.get_mut(&first_win) {
                    if w.title == "Unloved Application"
                        || w.title == "Unloved Window"
                        || w.title.is_empty()
                    {
                        w.title = bundle_title.clone();
                    }
                }
            }
            st.bundle_title = Some(bundle_title);
        }
    }
    crate::event_loop::nsapp_run(app, ptr::null());
    0
}
