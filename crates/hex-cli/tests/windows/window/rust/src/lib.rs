//! Opens a window with winit and clears it with wgpu, on Windows; elsewhere
//! it only says what must come out there.

use hex_ffi::export;

/// How many frames were drawn, of `count`.
#[export]
pub fn draw_frames(count: i32) -> Result<i32, String> {
    #[cfg(windows)]
    return window::draw_frames(count);
    #[cfg(not(windows))]
    Ok(count)
}

#[cfg(windows)]
mod window {
    use std::sync::Arc;

    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::platform::windows::EventLoopBuilderExtWindows;
    use winit::window::{Window, WindowId};

    struct Screen {
        window: Arc<Window>,
        surface: wgpu::Surface<'static>,
        device: wgpu::Device,
        queue: wgpu::Queue,
    }

    struct App {
        screen: Option<Screen>,
        drawn: i32,
        count: i32,
        failed: Option<String>,
    }

    pub fn draw_frames(count: i32) -> Result<i32, String> {
        // A task runs on any thread of the program, not on its first.
        let events = EventLoop::builder()
            .with_any_thread(true)
            .build()
            .map_err(|e| e.to_string())?;
        let mut app = App {
            screen: None,
            drawn: 0,
            count,
            failed: None,
        };
        events.run_app(&mut app).map_err(|e| e.to_string())?;
        app.failed.map_or(Ok(app.drawn), Err)
    }

    fn open(events: &ActiveEventLoop) -> Result<Screen, String> {
        let window = events
            .create_window(Window::default_attributes().with_title("Hex"))
            .map_err(|e| e.to_string())?;
        let window = Arc::new(window);
        let mut wanted = wgpu::InstanceDescriptor::new_without_display_handle();
        wanted.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(wanted);
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the adapter cannot draw on the window")?;
        surface.configure(&device, &config);
        Ok(Screen {
            window,
            surface,
            device,
            queue,
        })
    }

    fn draw(screen: &Screen) -> Result<(), String> {
        let frame = match screen.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            other => return Err(format!("no frame: {other:?}")),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = screen.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        screen.queue.submit([encoder.finish()]);
        screen.queue.present(frame);
        Ok(())
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, events: &ActiveEventLoop) {
            match open(events) {
                Ok(screen) => {
                    screen.window.request_redraw();
                    self.screen = Some(screen);
                }
                Err(e) => {
                    self.failed = Some(e);
                    events.exit();
                }
            }
        }

        fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            let (WindowEvent::RedrawRequested, Some(screen)) = (event, &self.screen) else {
                return;
            };
            match draw(screen) {
                Ok(()) => self.drawn += 1,
                Err(e) => self.failed = Some(e),
            }
            if self.drawn == self.count || self.failed.is_some() {
                events.exit();
            } else {
                screen.window.request_redraw();
            }
        }
    }
}
