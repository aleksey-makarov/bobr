use cursive::Vec2;
use cursive::backend::Backend;
use cursive::backends::termion::{Backend as TermionBackend, termion::terminal_size_fd};
use cursive::event::Event;
use cursive::style::{Color, ColorPair, Effect};
use std::fs::File;
use std::io;

pub(super) fn init() -> io::Result<Box<dyn Backend>> {
    let tty = File::open("/dev/tty")?;
    let inner = TermionBackend::init()?;
    Ok(Box::new(Terminal { inner, tty }))
}

struct Terminal {
    inner: Box<dyn Backend>,
    tty: File,
}

impl Backend for Terminal {
    fn screen_size(&self) -> Vec2 {
        // The editor writes to /dev/tty even when stdout is redirected.
        terminal_size_fd(&self.tty)
            .map(Vec2::from)
            .unwrap_or_else(|_| self.inner.screen_size())
    }

    fn poll_event(&mut self) -> Option<Event> {
        self.inner.poll_event()
    }

    fn set_title(&mut self, title: String) {
        self.inner.set_title(title);
    }

    fn refresh(&mut self) {
        self.inner.refresh();
    }

    fn has_colors(&self) -> bool {
        self.inner.has_colors()
    }

    fn move_to(&self, pos: Vec2) {
        self.inner.move_to(pos);
    }

    fn print(&self, text: &str) {
        self.inner.print(text);
    }

    fn clear(&self, color: Color) {
        self.inner.clear(color);
    }

    fn set_color(&self, colors: ColorPair) -> ColorPair {
        self.inner.set_color(colors)
    }

    fn set_effect(&self, effect: Effect) {
        self.inner.set_effect(effect);
    }

    fn is_persistent(&self) -> bool {
        self.inner.is_persistent()
    }

    fn unset_effect(&self, effect: Effect) {
        self.inner.unset_effect(effect);
    }

    fn name(&self) -> &str {
        self.inner.name()
    }
}
