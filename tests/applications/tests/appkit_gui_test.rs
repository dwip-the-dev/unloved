use unloved_appkit::ensure_appkit_initialized;
use unloved_coregraphics::{
    current_cg_context, set_current_cg_context, CGContext, CGPoint, CGRect, CGSize,
};
use unloved_graphics::Framebuffer;
use unloved_objc::msg_send::unloved_objc_msgSend;
use unloved_objc::{objc_get_class, sel_register_name, Id, Sel};

#[test]
fn appkit_colors_and_bezier_fill_render_into_cgcontext() {
    ensure_appkit_initialized();

    let color_cls = unsafe { objc_get_class(c"NSColor".as_ptr()) };
    let bezier_cls = unsafe { objc_get_class(c"NSBezierPath".as_ptr()) };
    assert!(!color_cls.is_null());
    assert!(!bezier_cls.is_null());

    let rgba_sel = sel_register_name(c"colorWithRed:green:blue:alpha:".as_ptr());
    let set_fill_sel = sel_register_name(c"setFill".as_ptr());
    let fill_rect_sel = sel_register_name(c"fillRect:".as_ptr());

    let send_rgba: extern "C" fn(Id, Sel, f64, f64, f64, f64) -> Id =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let send0: extern "C" fn(Id, Sel) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let send_rect: extern "C" fn(Id, Sel, CGRect) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

    let blue = send_rgba(color_cls.cast(), rgba_sel, 0.0, 0.0, 1.0, 1.0);
    assert!(!blue.is_null());

    let mut fb = Framebuffer::new(100, 80);
    let mut ctx = CGContext::from_borrowed_framebuffer(&mut fb);
    set_current_cg_context(&raw mut ctx);
    assert!(!current_cg_context().is_null());

    send0(blue, set_fill_sel);
    send_rect(
        bezier_cls.cast(),
        fill_rect_sel,
        CGRect {
            origin: CGPoint { x: 10.0, y: 10.0 },
            size: CGSize {
                width: 20.0,
                height: 20.0,
            },
        },
    );
    set_current_cg_context(std::ptr::null_mut());

    // Bottom-left Cocoa origin (10,10, 20x20) maps to Y = [50..70) in 80px framebuffer.
    let inside = fb.pixels()[55 * 100 + 15];
    let outside = fb.pixels()[5 * 100 + 15];
    assert_eq!(inside & 0x00ff_ffff, 0x0000_00ff);
    assert_eq!(outside & 0x00ff_ffff, 0x00ff_ffff);
}
