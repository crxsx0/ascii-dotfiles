//! Glass widgets on the desktop, between the penguin and the windows.
//!
//!   config.rs   reads widgets.conf
//!   info.rs     reads the time and the state of the machine
//!   widget.rs   what each widget shows and its layout
//!   canvas.rs   draws glass and text
//!   main.rs     talks to Wayland and decides when to redraw
mod canvas;
mod config;
mod info;
mod widget;

use std::{
    fs,
    os::{fd::AsFd, unix::process::CommandExt},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use ab_glyph::FontVec;
use memmap2::MmapMut;
use rustix::{
    event::{poll, PollFd, PollFlags, Timespec},
    fs::{ftruncate, memfd_create, MemfdFlags},
};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

use widget::{Content, Kind, Style};

type Error = Box<dyn std::error::Error>;

/// Id of the throwaway surface that measures the screen; widgets use 0, 1, 2...
const PROBE: usize = Kind::ALL.len();

#[derive(Default)]
struct State {
    sizes: [Option<(u32, u32)>; PROBE + 1], // set once the compositor accepts each surface
    busy: [bool; PROBE],                    // buffers the compositor is still reading
    closed: bool,
}

struct Panel {
    id: usize,
    kind: Kind,
    surface: wl_surface::WlSurface,
    buffer: wl_buffer::WlBuffer,
    pixels: MmapMut,
    width: usize,
    height: usize,
    shown: Option<Content>,
}

fn main() -> Result<(), Error> {
    let config = config::Config::load();
    let modified = config::modified();
    let font = |key: &str| -> Result<FontVec, Error> {
        let path = config.text(key);
        let data = fs::read(path).map_err(|e| format!("can't read {key} {path}: {e}"))?;
        Ok(FontVec::try_from_vec(data)?)
    };

    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;
    let mut state = State::default();

    // Ask for the whole screen once, just to learn how big it is
    let probe = compositor.create_surface(&qh, ());
    let probe_layer = layer_shell.get_layer_surface(&probe, None, Layer::Bottom, "probe".into(), &qh, PROBE);
    probe_layer.set_anchor(Anchor::all());
    probe_layer.set_exclusive_zone(-1);
    probe.commit();
    while state.sizes[PROBE].is_none() && !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }
    probe_layer.destroy();
    probe.destroy();
    let (screen_w, screen_h) = state.sizes[PROBE].unwrap_or((1920, 1080));

    let style = Style {
        regular: font("font")?,
        bold: font("font_bold")?,
        glass: canvas::Glass { tint: config.number("tint", 0.45), sheen: config.number("sheen", 0.12) },
        scale: (screen_h as f32 / 1080.0).min(screen_w as f32 / 1920.0),
    };

    let mut panels = Vec::new();
    for (id, (kind, name)) in Kind::ALL.into_iter().enumerate() {
        let Some((x, y)) = config.position(name) else { continue };
        let px = |n: f32| (n * style.scale).round() as i32;
        let (width, height) = (px(kind.size().0), px(kind.size().1));

        let surface = compositor.create_surface(&qh, ());
        let layer = layer_shell.get_layer_surface(&surface, None, Layer::Bottom, format!("widget-{name}"), &qh, id);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_margin(px(y), 0, 0, px(x));
        layer.set_size(width as u32, height as u32);
        layer.set_exclusive_zone(-1);
        let no_input = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&no_input)); // clicks go through
        surface.commit();

        // Memory shared with the compositor
        let bytes = width * height * 4;
        let memory = memfd_create("widget", MemfdFlags::CLOEXEC)?;
        ftruncate(&memory, bytes as u64)?;
        let pool = shm.create_pool(memory.as_fd(), bytes, &qh, ());
        let buffer = pool.create_buffer(0, width, height, width * 4, wl_shm::Format::Argb8888, &qh, id);
        // SAFETY: the memory is private to us and the compositor
        let pixels = unsafe { MmapMut::map_mut(&memory)? };
        let (width, height) = (width as usize, height as usize);
        panels.push(Panel { id, kind, surface, buffer, pixels, width, height, shown: None });
    }

    let refresh = Duration::from_secs_f32(config.number("refresh", 2.0).clamp(0.5, 60.0));
    let mut cpu = info::Cpu::default();
    let mut next_tick = Instant::now();

    loop {
        queue.dispatch_pending(&mut state)?;
        if state.closed {
            sleep(Duration::from_secs(1)); // e.g. the monitor was unplugged
            return restart();
        }

        let ready = panels.iter().all(|p| state.sizes[p.id].is_some());
        if ready && Instant::now() >= next_tick {
            next_tick = Instant::now() + refresh;
            let current = config::modified();
            if current.is_some() && current != modified {
                return restart(); // settings were saved: start over with the new ones
            }
            if !info::fullscreen() {
                for panel in &mut panels {
                    let content = panel.kind.read(&mut cpu);
                    if panel.shown.as_ref() == Some(&content) || state.busy[panel.id] {
                        continue;
                    }
                    let (width, height) = (panel.width, panel.height);
                    let mut canvas = canvas::Canvas { pixels: &mut panel.pixels, width, height };
                    content.draw(&mut canvas, &style);
                    panel.shown = Some(content);
                    panel.surface.attach(Some(&panel.buffer), 0, 0);
                    panel.surface.damage_buffer(0, 0, width as i32, height as i32);
                    panel.surface.commit();
                    state.busy[panel.id] = true;
                }
            }
        }

        // Sleep until the next reading or until the compositor says something
        queue.flush()?;
        if let Some(guard) = queue.prepare_read() {
            let left = if ready { next_tick.saturating_duration_since(Instant::now()) } else { refresh };
            let timeout = Timespec { tv_sec: left.as_secs() as _, tv_nsec: left.subsec_nanos() as _ };
            let readable = {
                let fd = guard.connection_fd();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                poll(&mut fds, Some(&timeout)).unwrap_or(0) > 0
            };
            if readable {
                guard.read()?;
            }
        }
    }
}

/// Replaces this process with a fresh copy of itself.
fn restart() -> Result<(), Error> {
    Err(Command::new(std::env::current_exe()?).exec().into())
}

impl Dispatch<ZwlrLayerSurfaceV1, usize> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        id: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                state.sizes[*id] = Some((width, height));
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        id: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.busy[*id] = false;
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore ZwlrLayerShellV1);
