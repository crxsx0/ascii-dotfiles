//! Animated ASCII figures, drawn on the desktop background.
//! `penguin` draws the penguin; `penguin moon` draws moon.txt with moon.conf.
//!
//!   config.rs   reads the settings
//!   figure.rs   decides which glyph goes in each cell (the motion)
//!   painter.rs  turns cells into pixels
//!   system.rs   checks for battery and fullscreen windows
//!   main.rs     talks to Wayland and keeps the pace
mod config;
mod figure;
mod painter;
mod system;

use std::{
    os::{fd::AsFd, unix::process::CommandExt},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use rustix::{
    event::{poll, PollFd, PollFlags, Timespec},
    fs::{ftruncate, memfd_create, MemfdFlags},
};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer, wl_callback, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

type Error = Box<dyn std::error::Error>;

#[derive(Default)]
struct State {
    ready: bool,         // the compositor accepted the surface
    size: (u32, u32),    // size it gave us
    frame_pending: bool, // the previous frame isn't on screen yet
    busy: [bool; 2],     // buffers the compositor is still reading
    closed: bool,
}

fn main() -> Result<(), Error> {
    let config = config::Config::load();
    let modified = config::modified();
    let mut figure = figure::Figure::new(&config);
    let tick_for = |key, default: f32| Duration::from_secs_f32(1.0 / config.number(key, default).clamp(1.0, 60.0));
    let (tick, battery_tick) = (tick_for("fps", 12.0), tick_for("battery_fps", 6.0));

    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ())?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;

    let surface = compositor.create_surface(&qh, ());
    let layer = layer_shell.get_layer_surface(&surface, None, Layer::Background, config::figure(), &qh, ());
    layer.set_exclusive_zone(-1); // don't get pushed around by the bar

    // Ask for the whole screen first, just to learn how big it is
    let mut state = State::default();
    layer.set_anchor(Anchor::all());
    layer.set_size(0, 0);
    surface.commit();
    while !state.ready && !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }
    let (screen_w, screen_h) = (state.size.0 as usize, state.size.1 as usize);
    let percent = config.number("height", 82usize); // of the screen, with `cell = auto`
    let auto_size = (screen_h * percent / 100 / figure.rows).min(screen_w / figure.cols);
    let painter = painter::Painter::new(&config, auto_size);
    let size = painter.size;
    let (width, height) = (figure.cols * size, figure.rows * size);

    // Then take only the corner we need
    state.ready = false;
    let room = screen_w.saturating_sub(width) as i32;
    let margin = config.number("margin", 120).min(room / 2);
    if let Some((x, y)) = config.point("position") {
        // Same units as the widgets: px on a 1920x1080 screen
        let scale = (screen_h as f32 / 1080.0).min(screen_w as f32 / 1920.0);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_margin((y * scale) as i32, 0, 0, (x * scale) as i32);
    } else {
        layer.set_anchor(match config.text("position") {
            "left" => Anchor::Bottom | Anchor::Left,
            "center" => Anchor::Bottom,
            _ => Anchor::Bottom | Anchor::Right,
        });
        layer.set_margin(0, margin, 0, margin);
    }
    layer.set_size(width as u32, height as u32);
    let no_input = compositor.create_region(&qh, ());
    surface.set_input_region(Some(&no_input)); // clicks go through
    surface.commit();

    // Memory shared with the compositor: two images, so we never paint the visible one
    let bytes = width * height * 4;
    let memory = memfd_create("penguin", MemfdFlags::CLOEXEC)?;
    ftruncate(&memory, bytes as u64 * 2)?;
    let mut map = unsafe { memmap2::MmapMut::map_mut(&memory)? };
    let pool = shm.create_pool(memory.as_fd(), bytes as i32 * 2, &qh, ());
    let buffers = [0usize, 1].map(|i| {
        let (w, h) = (width as i32, height as i32);
        pool.create_buffer((i * bytes) as i32, w, h, w * 4, wl_shm::Format::Argb8888, &qh, i)
    });

    // What each buffer currently holds, so only changed cells get repainted
    let empty = figure::Cell { base: figure::EMPTY, glyph: figure::EMPTY };
    let mut painted = [vec![empty; figure.cols * figure.rows], vec![empty; figure.cols * figure.rows]];
    let mut last = 0;
    let mut cells = Vec::new();

    let mut paused = false;
    let mut current_tick = tick;
    let start = Instant::now();
    let mut next_frame = start;
    let mut next_check = start;

    loop {
        queue.dispatch_pending(&mut state)?;
        let now = Instant::now();

        // Settings were saved: start over with the new ones
        if now >= next_check {
            next_check = now + Duration::from_secs(1);
            let current = config::modified();
            if current.is_some() && current != modified {
                return restart();
            }
            paused = system::fullscreen();
            current_tick = if system::on_battery() { battery_tick } else { tick };
        }
        if state.closed {
            sleep(Duration::from_secs(1)); // e.g. the monitor was unplugged
            return restart();
        }

        let free = [1 - last, last].into_iter().find(|&i| !state.busy[i]);
        if let (true, false, true, Some(i)) = (state.ready && !paused, state.frame_pending, now >= next_frame, free) {
            next_frame = now + current_tick;
            figure.frame((now - start).as_secs_f32(), &mut cells);
            let image = &mut map[i * bytes..(i + 1) * bytes];
            for r in 0..figure.rows {
                let mut span: Option<(usize, usize)> = None; // changed columns in this row
                for c in 0..figure.cols {
                    let n = r * figure.cols + c;
                    let cell = cells[n];
                    if cell != painted[i][n] {
                        painter.paint(image, width, c, r, cell);
                    }
                    if cell != painted[i][n] || cell != painted[last][n] {
                        span = Some((span.map_or(c, |s| s.0), c));
                    }
                }
                if let Some((from, to)) = span {
                    let (x, y, w) = (from * size, r * size, (to - from + 1) * size);
                    surface.damage_buffer(x as i32, y as i32, w as i32, size as i32);
                }
            }
            painted[i].copy_from_slice(&cells);
            last = i;
            surface.attach(Some(&buffers[i]), 0, 0);
            surface.frame(&qh, ());
            surface.commit();
            state.busy[i] = true;
            state.frame_pending = true;
        }

        // Sleep until the next frame or until the compositor says something
        queue.flush()?;
        if let Some(guard) = queue.prepare_read() {
            let waiting_for_tick = state.ready && !paused && !state.frame_pending && next_frame > now;
            let deadline = if waiting_for_tick { next_frame.min(next_check) } else { next_check };
            let left = deadline.saturating_duration_since(Instant::now());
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
    Err(Command::new(std::env::current_exe()?).args(std::env::args_os().skip(1)).exec().into())
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                state.size = (width, height);
                state.ready = true;
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.frame_pending = false;
    }
}

impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.busy[*index] = false;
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
