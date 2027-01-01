//! The icon of the window on Wayland.
//!
//! A Wayland desktop takes the icon of a window from an installed `.desktop` file, which a
//! portable program does not have. Newer desktops (KDE Plasma 6.3 and others) also accept the
//! picture from the program itself: the protocol `xdg-toplevel-icon`, which winit does not speak.
//! Where the desktop does not know it, nothing happens.

use std::io::Write;
use std::os::fd::AsFd;
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_registry, wl_shm, wl_shm::WlShm, wl_shm_pool::WlShmPool};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::{self, XdgToplevelIconManagerV1};
use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_v1::XdgToplevelIconV1;
use winit::platform::wayland::WindowExtWayland;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;

/// The desktop takes the one that fits: title bar, task bar, switcher.
const SIZES: [u32; 5] = [32, 48, 64, 128, 256];

struct Nothing;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nothing {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<XdgToplevelIconManagerV1, ()> for Nothing {
    fn event(_: &mut Self, _: &XdgToplevelIconManagerV1, _: xdg_toplevel_icon_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(Nothing: ignore WlShm);
delegate_noop!(Nothing: ignore WlBuffer);
delegate_noop!(Nothing: WlShmPool);
delegate_noop!(Nothing: XdgToplevelIconV1);

/// Gives the window its icon. Fails with the reason when the desktop takes none.
pub fn set(window: &Window) -> anyhow::Result<()> {
    let (Some(top), Ok(display)) = (window.xdg_toplevel(), window.display_handle()) else { return Ok(()) };
    let RawDisplayHandle::Wayland(display) = display.as_raw() else { return Ok(()) };
    // Both pointers belong to the window and outlive this call. The connection is the one the
    // window uses; the queue is our own, so its events stay with it.
    let conn = Connection::from_backend(unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) });
    let top = XdgToplevel::from_id(&conn, unsafe { ObjectId::from_ptr(XdgToplevel::interface(), top.as_ptr().cast()) }?)?;

    let (globals, mut queue) = registry_queue_init::<Nothing>(&conn)?;
    let qh = queue.handle();
    let manager: XdgToplevelIconManagerV1 = globals.bind(&qh, 1..=1, ())?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ())?;

    let mut pixels = Vec::new();
    let mut places = Vec::new();
    for size in SIZES {
        let i = crate::icon::rgba(size);
        places.push((pixels.len() as i32, i.width as i32));
        // Premultiplied ARGB, the lowest byte first.
        pixels.extend(i.rgba.chunks_exact(4).flat_map(|p| {
            let by = |v: u8| (v as u16 * p[3] as u16 / 255) as u8;
            [by(p[2]), by(p[1]), by(p[0]), p[3]]
        }));
    }
    let mut file = std::fs::File::from(rustix::fs::memfd_create("gh-finishline-icon", rustix::fs::MemfdFlags::CLOEXEC)?);
    file.write_all(&pixels)?;

    let pool = shm.create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
    let icon = manager.create_icon(&qh, ());
    let buffers: Vec<WlBuffer> = places.iter().map(|(at, size)| pool.create_buffer(*at, *size, *size, size * 4, wl_shm::Format::Argb8888, &qh, ())).collect();
    for b in &buffers {
        icon.add_buffer(b, 1);
    }
    manager.set_icon(&top, Some(&icon));
    queue.roundtrip(&mut Nothing)?;
    // The desktop has its own copy by now.
    icon.destroy();
    buffers.iter().for_each(WlBuffer::destroy);
    pool.destroy();
    manager.destroy();
    conn.flush()?;
    Ok(())
}
