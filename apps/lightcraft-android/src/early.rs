//! Keeps what Android reports before there is a window away from eframe, which takes any event of a
//! window it hasn't opened for the end and closes the app. A fold, or a change in the phone's
//! settings, while the app starts would do that.

use eframe::{EframeWinitApplication, UserEvent};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

pub struct NotBeforeTheWindow<'a> {
    eframe: EframeWinitApplication<'a>,
    opened: bool,
}

impl<'a> NotBeforeTheWindow<'a> {
    pub fn new(eframe: EframeWinitApplication<'a>) -> Self {
        Self { eframe, opened: false }
    }
}

impl ApplicationHandler<UserEvent> for NotBeforeTheWindow<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.opened = true;
        self.eframe.resumed(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        // (nothing is lost: the window is opened with the size, scale and focus of that moment)
        if self.opened {
            self.eframe.window_event(event_loop, window, event);
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        if self.opened {
            self.eframe.device_event(event_loop, device, event);
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.eframe.new_events(event_loop, cause);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        self.eframe.user_event(event_loop, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.about_to_wait(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.memory_warning(event_loop);
    }
}
